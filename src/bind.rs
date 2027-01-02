//! `paperlock bind`: find unwrapped numbers in the paper that are in the results, and wrap them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};

use pipeline_core::tex::{group, mask};
use serde_json::Value;

use crate::check::{collect_files, is_one_of_several_seeds, slashed};
use crate::config::Config;
use crate::format::{Format, render_mean_std};
use crate::source;

/// The line `bind` adds to a preamble that has no `\pl` yet.
const DEFINITION: &str = "\\newcommand{\\pl}[2]{#2} % paperlock\n";

/// One place a number can come from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Origin {
    /// Results file, relative to the project root, with `/`.
    source: String,
    /// Dotted path inside it.
    path: String,
    mean_std: bool,
}

struct Entry {
    origin: Origin,
    values: Vec<Value>,
    /// Text of the row the value is in, for a readable key.
    label: Option<String>,
    single_seed: bool,
}

/// A number written in the paper.
struct Number {
    span: Range<usize>,
    /// Without thousands separators; `mean ± std` for a pair.
    shown: String,
    decimals: usize,
    pair: bool,
}

/// What `bind` proposes.
#[derive(Debug, Default)]
pub struct Plan {
    /// New text of each file that changes.
    pub files: Vec<(PathBuf, String)>,
    /// `paperlock.toml` with the new entries, when there are any.
    pub config: Option<(PathBuf, String)>,
    /// The diff to show, and the numbers left alone.
    pub report: String,
    pub wrapped: usize,
    pub ambiguous: usize,
}

fn command_name(code: &str, at: usize) -> &str {
    let rest = &code[at + 1..];
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic() && c != '@')
        .unwrap_or(rest.len());
    &rest[..end]
}

fn bracket(code: &str, at: usize) -> Option<usize> {
    if !code[at..].starts_with('[') {
        return None;
    }
    code[at..].find(']').map(|p| at + p + 1)
}

fn spaces(code: &str, at: usize) -> usize {
    at + code[at..].len() - code[at..].trim_start_matches([' ', '\t', '\n', '\r']).len()
}

/// How many `{}` arguments of `\name` hold no number a reader takes from an experiment.
fn skipped_arguments(name: &str) -> usize {
    match name {
        "ref" | "eqref" | "cref" | "Cref" | "autoref" | "pageref" | "label" | "input"
        | "include" | "includegraphics" | "vspace" | "hspace" | "url" | "href" | "num" | "SI"
        | "qty" | "cmidrule" | "cline" | "usepackage" | "documentclass" | "bibliography"
        | "bibliographystyle" | "scalebox" | "color" | "textcolor" | "cellcolor" | "rowcolor"
        // `soul` cannot typeset a command with arguments inside these.
        | "arxiv" | "hl" | "ul" | "st" | "so" | "caps" => 1,
        "setlength" | "addtolength" | "setcounter" | "addtocounter" | "multicolumn"
        | "multirow" | "resizebox" | "newcommand" | "renewcommand" | "providecommand" | "rule"
        | "pl" => 2,
        "definecolor" => 3,
        n if n.starts_with("cite") || n.ends_with("cite") => 1,
        _ => 0,
    }
}

/// Byte ranges of a file where numbers are markup, not results.
fn markup(code: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    if let Some(at) = code.find("\\begin{document}") {
        out.push(0..at);
    }
    for end in ["\\end{document}", "\\begin{thebibliography}"] {
        if let Some(at) = code.find(end) {
            out.push(at..code.len());
        }
    }
    for (at, _) in code.match_indices('\\') {
        let name = command_name(code, at);
        if name.is_empty() {
            // `\\[2pt]`
            if code[at + 1..].starts_with('\\')
                && let Some(end) = bracket(code, at + 2)
            {
                out.push(at..end);
            }
            continue;
        }
        let mut to = at + 1 + name.len();
        to += usize::from(code[to..].starts_with('*'));
        let mut arguments = skipped_arguments(name);
        if name == "begin"
            && let Some(env) = group(code, to)
        {
            arguments = match &code[env] {
                "tabular" | "array" | "minipage" => 2,
                "tabular*" | "tabularx" => 3,
                _ => 1,
            };
        }
        // `\name[options]{a}[more]{b}`; `(lr)` follows `\cmidrule`.
        let mut taken = 0;
        loop {
            let next = spaces(code, to);
            if let Some(end) = bracket(code, next) {
                to = end;
            } else if code[next..].starts_with('(') && name == "cmidrule" {
                to = code[next..].find(')').map_or(code.len(), |p| next + p + 1);
            } else if taken < arguments
                && let Some(g) = group(code, next)
            {
                to = (g.end + 1).min(code.len());
                taken += 1;
            } else {
                break;
            }
        }
        out.push(at..to);
    }
    out
}

/// Words that make the number after them a label: `Section 3`, `Table~2`.
fn after_label(before: &str) -> bool {
    const LABELS: [&str; 14] = [
        "section",
        "sec.",
        "table",
        "tab.",
        "figure",
        "fig.",
        "equation",
        "eq.",
        "appendix",
        "chapter",
        "algorithm",
        "theorem",
        "step",
        "arxiv:",
    ];
    let before = before.trim_end_matches([' ', '~', '\t', '\n', '(']);
    let tail: String = before
        .chars()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>()
        .to_ascii_lowercase();
    LABELS.iter().any(|l| tail.ends_with(l))
}

/// The end of the digits at `at`, with thousands separators (`,`, `\,`, `{,}`) and one decimal
/// part, and the number without the separators.
fn digits(code: &str, at: usize) -> (usize, String, usize) {
    let take = |from: usize| {
        code[from..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(code.len(), |p| from + p)
    };
    let mut end = take(at);
    let mut clean = code[at..end].to_string();
    if end - at <= 3 {
        'groups: loop {
            for sep in ["{,}", "\\,", ","] {
                if let Some(rest) = code[end..].strip_prefix(sep) {
                    let start = code.len() - rest.len();
                    let stop = take(start);
                    if stop - start == 3 {
                        clean.push_str(&code[start..stop]);
                        end = stop;
                        continue 'groups;
                    }
                }
            }
            break;
        }
    }
    let mut decimals = 0;
    if code[end..].starts_with('.') {
        let stop = take(end + 1);
        if stop > end + 1 {
            decimals = stop - end - 1;
            clean.push_str(&code[end..stop]);
            end = stop;
        }
    }
    (end, clean, decimals)
}

/// Whether the number at `span` can be a result, judged by what touches it.
fn may_be_result(code: &str, span: &Range<usize>, clean: &str, decimals: usize) -> bool {
    let before = &code[..span.start];
    let after = &code[span.end..];
    let mut back = before.chars().rev();
    let previous = back.next().unwrap_or(' ');
    let joined = previous.is_alphabetic()
        || matches!(previous, '.' | '_' | '^' | '#' | '\\')
        || (previous == '-' && back.next().is_some_and(char::is_alphanumeric))
        || before.ends_with("_{")
        || before.ends_with("^{");
    let unit = after.starts_with(|c: char| c.is_alphabetic())
        || [
            "\\linewidth",
            "\\textwidth",
            "\\columnwidth",
            "\\baselineskip",
        ]
        .iter()
        .any(|w| after.starts_with(w));
    let more = after.starts_with('.') && after[1..].starts_with(|c: char| c.is_ascii_digit());
    let percent = after.starts_with("\\%");
    // The `1.5` of `1.5\times10^{20}` is not the number.
    let power = ["\\times", "\\cdot"].iter().any(|op| {
        after
            .trim_start()
            .strip_prefix(op)
            .is_some_and(|rest| rest.trim_start_matches([' ', '{']).starts_with("10^"))
    });
    let year = decimals == 0 && !percent && clean.len() == 4 && ("1900"..="2100").contains(&clean);
    let telling = decimals > 0 || percent || clean.trim_start_matches('-').len() >= 3;
    !joined && !unit && !more && !power && !year && telling && !after_label(before)
}

/// The position after a `±` that follows `at`.
fn plus_minus(code: &str, at: usize) -> Option<usize> {
    let skip = |from: usize| {
        from + code[from..].len() - code[from..].trim_start_matches([' ', '$', '~']).len()
    };
    let at = skip(at);
    let rest = code[at..]
        .strip_prefix("\\pm")
        .or_else(|| code[at..].strip_prefix('±'))?;
    Some(skip(code.len() - rest.len()))
}

fn numbers(text: &str) -> Vec<Number> {
    let code = mask(text);
    let skip = markup(&code);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = code[from..].find(|c: char| c.is_ascii_digit()) {
        let at = from + p;
        let (mut end, mut clean, decimals) = digits(&code, at);
        from = end;
        if skip.iter().any(|r| r.contains(&at)) {
            continue;
        }
        // A minus sign that is not a range or a hyphen.
        let mut start = at;
        for minus in ["-", "−"] {
            if let Some(head) = code[..at].strip_suffix(minus)
                && !head.ends_with(|c: char| c.is_alphanumeric() || c == '-')
            {
                start = head.len();
                clean.insert(0, '-');
            }
        }
        if !may_be_result(&code, &(start..end), &clean, decimals) {
            continue;
        }
        let mut pair = false;
        if let Some(second) = plus_minus(&code, end)
            && code[second..].starts_with(|c: char| c.is_ascii_digit())
        {
            let (stop, std, _) = digits(&code, second);
            clean = format!("{clean} ± {std}");
            end = stop;
            from = stop;
            pair = true;
        }
        out.push(Number {
            span: start..end,
            shown: clean,
            decimals,
            pair,
        });
    }
    out
}

fn numeric(v: &Value) -> bool {
    crate::format::number(v).is_ok_and(f64::is_finite) && !v.is_boolean()
}

fn label_of(row: &Value) -> Option<String> {
    let row = row.as_object()?;
    ["name", "model", "method", "system", "dataset", "task", "id"]
        .iter()
        .find_map(|k| row.get(*k).and_then(Value::as_str))
        .map(str::to_string)
}

fn join(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}.{key}")
    }
}

/// Every number in a results file, and every column that has a mean and a spread.
fn entries(data: &Value, at: &str, label: Option<&str>, source: &str, out: &mut Vec<Entry>) {
    let entry = |path: String, mean_std: bool, values: Vec<Value>| Entry {
        single_seed: !mean_std && is_one_of_several_seeds(data, &path),
        origin: Origin {
            source: source.to_string(),
            path,
            mean_std,
        },
        values,
        label: label.map(str::to_string),
    };
    let mut walk = vec![(at.to_string(), data, label.map(str::to_string))];
    while let Some((path, v, label)) = walk.pop() {
        match v {
            Value::Object(m) => {
                for (k, child) in m {
                    // A path cannot name a key that has a dot in it.
                    if !k.contains('.') && !k.to_ascii_lowercase().contains("seed") {
                        walk.push((join(&path, k), child, label.clone()));
                    }
                }
            }
            Value::Array(a) => {
                for (i, child) in a.iter().enumerate() {
                    let label = label_of(child).or_else(|| label.clone());
                    walk.push((join(&path, &i.to_string()), child, label));
                }
                if a.len() < 2 {
                    continue;
                }
                let columns: BTreeSet<&String> = a
                    .iter()
                    .filter_map(Value::as_object)
                    .flat_map(serde_json::Map::keys)
                    .filter(|k| !k.contains('.') && !k.to_ascii_lowercase().contains("seed"))
                    .collect();
                for k in columns {
                    let column = join(&path, k);
                    if let Ok(values) = source::column(data, &column)
                        && values.iter().all(numeric)
                    {
                        out.push(entry(column, true, values));
                    }
                }
                if !path.is_empty() && a.iter().all(numeric) {
                    out.push(entry(path, true, a.clone()));
                }
            }
            v if numeric(v) && !path.is_empty() => {
                let mut e = entry(path, false, vec![v.clone()]);
                e.label = label;
                out.push(e);
            }
            _ => {}
        }
    }
}

/// The formats under which `entry` prints as the number in the paper.
fn formats(entry: &Entry, n: &Number) -> Option<Format> {
    if entry.origin.mean_std != n.pair {
        return None;
    }
    let plain = if n.decimals == 0 {
        Format::Int
    } else {
        Format::Fixed(n.decimals)
    };
    // A whole number is too little to round a result to: `28` is not 28.07.
    let rounded = plain == Format::Int
        && entry
            .values
            .iter()
            .any(|v| crate::format::number(v).is_ok_and(|x| x.fract().abs() > f64::EPSILON));
    [plain, Format::Percent(n.decimals)]
        .into_iter()
        .filter(|f| !(rounded && *f == Format::Int))
        .find(|f| {
            let printed = if n.pair {
                render_mean_std(*f, &entry.values)
            } else {
                f.render(&entry.values[0])
            };
            printed.is_ok_and(|p| p == n.shown)
        })
}

fn format_name(f: Format) -> String {
    match f {
        Format::Raw => "raw".into(),
        Format::Int => "int".into(),
        Format::Fixed(n) => format!("fixed:{n}"),
        Format::Percent(n) => format!("percent:{n}"),
    }
}

fn slug(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    s.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

/// The row and the last name of the path: the shortest key that could say what a number is.
fn short_key(entry: &Entry) -> String {
    let parts: Vec<&str> = entry.origin.path.split('.').collect();
    let last = parts
        .iter()
        .rev()
        .find(|p| p.parse::<usize>().is_err())
        .copied()
        .unwrap_or("value");
    let mut base = match &entry.label {
        Some(l) => slug(&format!("{l}-{last}")),
        None => slug(last),
    };
    if base.is_empty() {
        base = "value".into();
    }
    base
}

/// A key that says what the number is and is not taken yet. When `shared`, another result has
/// the same short key, so the whole path is tried first: `vit-b-ln`, not `ln`.
fn new_key(entry: &Entry, shared: bool, taken: &BTreeSet<String>) -> String {
    let base = short_key(entry);
    let long = slug(&entry.origin.path);
    let order = if shared {
        [long, base.clone()]
    } else {
        [base.clone(), long]
    };
    order
        .into_iter()
        .chain((2..=taken.len() + 2).map(|i| format!("{base}-{i}")))
        .find(|k| !k.is_empty() && !taken.contains(k))
        .unwrap_or(base)
}

fn quoted(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

struct Binder {
    config: Config,
    entries: Vec<Entry>,
    keys: BTreeSet<String>,
    bound: BTreeMap<(Origin, String), String>,
    added: String,
    skipped: Vec<Skipped>,
}

/// A number left alone, once for all the places that have it.
struct Skipped {
    why: String,
    /// `file:line`, without repeats.
    places: Vec<String>,
    times: usize,
}

impl Binder {
    fn skip(&mut self, why: String, at: String) {
        let i = self.skipped.iter().position(|s| s.why == why);
        let i = i.unwrap_or_else(|| {
            self.skipped.push(Skipped {
                why,
                places: Vec::new(),
                times: 0,
            });
            self.skipped.len() - 1
        });
        let skipped = &mut self.skipped[i];
        skipped.times += 1;
        if skipped.places.last() != Some(&at) {
            skipped.places.push(at);
        }
    }

    /// One line per number left alone, starting with the first place so an editor can open it.
    fn list_skipped(&self, report: &mut String) {
        for s in &self.skipped {
            let _ = write!(report, "{}  {}", s.places[0], s.why);
            if s.times > 1 {
                let _ = write!(report, " ({} times", s.times);
                let others: Vec<&str> = s
                    .places
                    .iter()
                    .skip(1)
                    .take(3)
                    .map(String::as_str)
                    .collect();
                if !others.is_empty() {
                    let _ = write!(report, "; also {}", others.join(", "));
                    let rest = s.places.len() - 1 - others.len();
                    if rest > 0 {
                        let _ = write!(report, " and {rest} more lines");
                    }
                }
                report.push(')');
            }
            report.push('\n');
        }
    }

    fn key(&mut self, i: usize, format: Format) -> String {
        let entry = &self.entries[i];
        let name = format_name(format);
        let id = (entry.origin.clone(), name.clone());
        if let Some(k) = self.bound.get(&id) {
            return k.clone();
        }
        let short = short_key(entry);
        let shared = self
            .entries
            .iter()
            .any(|e| e.origin != entry.origin && short_key(e) == short);
        let key = new_key(entry, shared, &self.keys);
        let _ = write!(
            self.added,
            "\n[[bind]]\nkey = {}\nsource = {}\npath = {}\nformat = {}\n",
            quoted(&key),
            quoted(&entry.origin.source),
            quoted(&entry.origin.path),
            quoted(&name),
        );
        if entry.origin.mean_std {
            self.added.push_str("stat = \"mean_std\"\n");
        }
        self.keys.insert(key.clone());
        self.bound.insert(id, key.clone());
        key
    }

    /// The new text of one file, if any number in it can be wrapped.
    fn file(&mut self, file: &Path, text: &str, plan: &mut Plan) -> Option<String> {
        let line_of = |at: usize| text[..at].matches('\n').count() + 1;
        let mut wraps: Vec<(Range<usize>, String)> = Vec::new();
        for n in numbers(text) {
            let fits: Vec<(usize, Format)> = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| formats(e, &n).map(|f| (i, f)))
                .collect();
            let at = format!("{}:{}", slashed(file), line_of(n.span.start));
            match fits.as_slice() {
                [] => {}
                [(i, format)] if !self.entries[*i].single_seed => {
                    let key = self.key(*i, *format);
                    let value = &text[n.span.clone()];
                    wraps.push((n.span, format!("\\pl{{{key}}}{{{value}}}")));
                }
                [(i, _)] => {
                    plan.ambiguous += 1;
                    let o = &self.entries[*i].origin;
                    let why = format!(
                        "{} left alone: {} in {} is one run of several seeds",
                        n.shown, o.path, o.source
                    );
                    self.skip(why, at);
                }
                many => {
                    plan.ambiguous += 1;
                    let list: Vec<String> = many
                        .iter()
                        .take(4)
                        .map(|(i, _)| {
                            let o = &self.entries[*i].origin;
                            format!("{} in {}", o.path, o.source)
                        })
                        .collect();
                    let rest = many.len() - list.len();
                    let more = if rest > 0 {
                        format!(" and {rest} more")
                    } else {
                        String::new()
                    };
                    let why = format!("{} is ambiguous: {}{more}", n.shown, list.join(", "));
                    self.skip(why, at);
                }
            }
        }
        if wraps.is_empty() {
            return None;
        }
        plan.wrapped += wraps.len();
        let mut new = text.to_string();
        for (span, with) in wraps.iter().rev() {
            new.replace_range(span.clone(), with);
        }
        for (i, (old, now)) in text.lines().zip(new.lines()).enumerate() {
            if old != now {
                let _ = writeln!(plan.report, "{}:{}\n- {old}\n+ {now}", slashed(file), i + 1);
            }
        }
        Some(new)
    }
}

/// The project's own styles and classes that the paper loads, directly or through each other.
fn local_styles(texts: &[(PathBuf, String)], here: &Path, root: &Path) -> Vec<String> {
    let mut queue: Vec<String> = texts.iter().map(|(_, t)| mask(t)).collect();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    while let Some(code) = queue.pop() {
        for (command, extension) in [
            ("\\usepackage", "sty"),
            ("\\RequirePackage", "sty"),
            ("\\documentclass", "cls"),
        ] {
            for (at, _) in code.match_indices(command) {
                let mut rest = code[at + command.len()..].trim_start();
                if rest.starts_with('[') {
                    rest = rest.split_once(']').map_or("", |(_, r)| r.trim_start());
                }
                let Some((names, _)) = rest.strip_prefix('{').and_then(|r| r.split_once('}'))
                else {
                    continue;
                };
                for name in names.split(',') {
                    let file = here.join(format!("{}.{extension}", name.trim()));
                    let Ok(file) = file.canonicalize() else {
                        continue;
                    };
                    if file.starts_with(root)
                        && seen.insert(file.clone())
                        && let Ok(text) = std::fs::read_to_string(&file)
                    {
                        found.push(mask(&text));
                        queue.push(mask(&text));
                    }
                }
            }
        }
    }
    found
}

/// Adds the definition of `\pl` to the preamble when no file of the paper has one. `false` when
/// there is no preamble to add it to.
fn define(
    texts: &[(PathBuf, String)],
    styles: &[String],
    new: &mut [Option<String>],
    report: &mut String,
) -> bool {
    let defined = texts
        .iter()
        .map(|(_, t)| mask(t))
        .chain(styles.iter().cloned())
        .any(|code| {
            // `\def\plotsize` does not define `\pl`.
            let bare = |d: &str| {
                code.match_indices(d).any(|(at, _)| {
                    !code[at + d.len()..].starts_with(|c: char| c.is_ascii_alphabetic())
                })
            };
            code.contains("{\\pl}")
                || code.contains("{paperlock}")
                || bare("\\def\\pl")
                || bare("\\newcommand\\pl")
        });
    if defined {
        return true;
    }
    for ((file, text), new) in texts.iter().zip(new) {
        let current = new.as_ref().unwrap_or(text);
        if let Some(at) = mask(current).find("\\begin{document}") {
            let mut with = current.clone();
            with.insert_str(at, DEFINITION);
            *new = Some(with);
            let _ = write!(report, "{}\n+ {DEFINITION}", slashed(file));
            return true;
        }
    }
    false
}

/// Proposes marks for the numbers in `paper` (and what it includes) that are in `results`.
pub fn plan(paper: &Path, results: &[PathBuf]) -> Result<Plan, String> {
    let here = match paper.parent() {
        Some(p) if !p.as_os_str().is_empty() && !paper.is_dir() => p,
        _ if paper.is_dir() => paper,
        _ => Path::new("."),
    };
    let start = here
        .canonicalize()
        .map_err(|e| format!("{}: {e}", here.display()))?;
    let config = if start
        .ancestors()
        .any(|d| d.join("paperlock.toml").is_file())
    {
        Config::discover(here)?
    } else {
        Config::parse(&start, "")?
    };
    let mut entries_found = Vec::new();
    for file in results {
        let full = file
            .canonicalize()
            .map_err(|e| format!("{}: {e}", file.display()))?;
        let relative = full.strip_prefix(&config.root).map_err(|_| {
            format!(
                "{} is outside {}, the folder of paperlock.toml.",
                file.display(),
                config.root.display()
            )
        })?;
        entries(
            &source::load(&full)?,
            "",
            None,
            &slashed(relative),
            &mut entries_found,
        );
    }
    entries_found.sort_by(|a, b| a.origin.cmp(&b.origin));
    let mut bound = BTreeMap::new();
    let mut keys = BTreeSet::new();
    for b in &config.bindings {
        keys.insert(b.key.clone());
        let origin = Origin {
            source: slashed(&b.source),
            path: b.path.clone(),
            mean_std: b.mean_std,
        };
        bound.insert((origin, format_name(b.format)), b.key.clone());
    }
    let mut binder = Binder {
        config,
        entries: entries_found,
        keys,
        bound,
        added: String::new(),
        skipped: Vec::new(),
    };

    let files = collect_files(&binder.config.root, &[paper.to_path_buf()])?.read;
    let mut texts = Vec::new();
    for file in files {
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        texts.push((file, text));
    }
    let mut plan = Plan::default();
    let mut new: Vec<Option<String>> = Vec::new();
    for (file, text) in &texts {
        new.push(binder.file(file, text, &mut plan));
    }
    binder.list_skipped(&mut plan.report);
    // Marks without a definition of `\pl` would stop the paper from compiling.
    let styles = local_styles(&texts, &start, &binder.config.root);
    if plan.wrapped > 0 && !define(&texts, &styles, &mut new, &mut plan.report) {
        return Err(format!(
            "{} has no \\begin{{document}}, so \\pl cannot be defined. Give bind the main .tex file.",
            paper.display()
        ));
    }
    plan.files = texts
        .into_iter()
        .zip(new)
        .filter_map(|((file, _), new)| new.map(|n| (file, n)))
        .collect();
    if !binder.added.is_empty() {
        let path = binder.config.root.join("paperlock.toml");
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = write!(plan.report, "paperlock.toml");
        for line in binder.added.lines() {
            let _ = write!(plan.report, "\n+ {line}");
        }
        plan.report.push('\n');
        let gap = if old.is_empty() || old.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        plan.config = Some((path, format!("{old}{gap}{}", binder.added)));
    }
    Ok(plan)
}

/// Writes the plan.
pub fn apply(plan: &Plan) -> Result<(), String> {
    for (path, text) in plan.files.iter().chain(plan.config.as_ref()) {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}
