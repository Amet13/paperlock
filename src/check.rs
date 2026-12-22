//! Comparing the numbers in the paper with the results files.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::config::Config;
use crate::scan::{self, Include, Mark};
use crate::source;

/// Most files followed from one main file.
const MAX_FILES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// The paper's number differs from the result.
    StaleNumber,
    /// The key is not in `paperlock.toml`.
    UnknownKey,
    /// The result could not be read, so the number is neither confirmed nor refuted.
    Unverifiable,
    /// The results a figure was drawn from changed after the figure was recorded.
    StaleFigure,
    /// A figure listed in `paperlock.toml` does not exist.
    MissingFigure,
    /// A figure has no record, or the figure file changed since it was recorded.
    UnlockedFigure,
    /// The number is bound to one run, but the export holds several runs that differ only by seed.
    SingleSeed,
    /// A bold table cell is no longer the best of its column.
    StaleBest,
    /// An `\input` file could not be found, so its numbers were not checked.
    UnreadFile,
}

pub use pipeline_core::Severity;

impl Rule {
    pub fn severity(self) -> Severity {
        match self {
            Self::StaleNumber | Self::UnknownKey | Self::StaleFigure | Self::MissingFigure => {
                Severity::Error
            }
            Self::Unverifiable
            | Self::UnlockedFigure
            | Self::SingleSeed
            | Self::StaleBest
            | Self::UnreadFile => Severity::Warning,
        }
    }

    pub fn fix_hint(self) -> &'static str {
        match self {
            Self::StaleNumber => "Run `paperlock fix` to rewrite the number.",
            Self::UnknownKey => "Add a [[bind]] for the key in paperlock.toml or remove the mark.",
            Self::Unverifiable => "Check the source file and path in paperlock.toml.",
            Self::StaleFigure => {
                "Redraw the figure from the new results, then run `paperlock lock`."
            }
            Self::MissingFigure => "Create the figure or fix its path in paperlock.toml.",
            Self::UnlockedFigure => "Run `paperlock lock` to record the figure and its results.",
            Self::SingleSeed => "Bind to an aggregate (mean over seeds) instead of one run.",
            Self::StaleBest => "Bold the new best cell of the column instead.",
            Self::UnreadFile => {
                "Fix the path, or move paperlock.toml to a folder that holds both files."
            }
        }
    }

    pub fn docs_url(self) -> String {
        "https://github.com/Amet13/paperlock#reference".to_string()
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::StaleNumber => "stale-number",
            Self::UnknownKey => "unknown-key",
            Self::Unverifiable => "unverifiable",
            Self::StaleFigure => "stale-figure",
            Self::MissingFigure => "missing-figure",
            Self::UnlockedFigure => "unlocked-figure",
            Self::SingleSeed => "single-seed",
            Self::StaleBest => "stale-best",
            Self::UnreadFile => "unread-file",
        }
    }
}

/// A path as reports show it: with `/`, also on Windows.
#[must_use]
pub fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn serialize_slashed<S: serde::Serializer>(path: &Path, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&slashed(path))
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// Always `paperlock` (the shared finding format names the tool).
    pub tool: &'static str,
    #[serde(serialize_with = "serialize_slashed")]
    pub file: PathBuf,
    pub line: usize,
    pub rule: Rule,
    pub severity: Severity,
    pub fix_hint: &'static str,
    pub docs_url: String,
    pub key: String,
    /// What the paper has.
    pub found: String,
    /// What the results say (only for `stale-number`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    pub message: String,
}

/// The files to scan, and the includes that could not be followed.
#[derive(Debug, Default)]
pub struct Files {
    pub read: Vec<PathBuf>,
    unread: Vec<(PathBuf, Include)>,
}

impl Files {
    /// One `unread-file` finding for each include that was not followed.
    pub fn unread(&self) -> impl Iterator<Item = Finding> {
        self.unread.iter().map(|(file, include)| {
            let rule = Rule::UnreadFile;
            let name = match &include.dir {
                Some(dir) => format!("{}/{}", dir.trim_end_matches('/'), include.name),
                None => include.name.clone(),
            };
            Finding {
                tool: "paperlock",
                file: file.clone(),
                line: include.line,
                rule,
                severity: rule.severity(),
                fix_hint: rule.fix_hint(),
                docs_url: rule.docs_url(),
                key: String::new(),
                message: format!(
                    "{name} was not found in the project, so the numbers in it were not checked."
                ),
                found: name,
                expected: None,
            }
        })
    }
}

/// The files to scan: a file and everything it includes, or every `.tex` file in a folder.
/// `project` is the folder of `paperlock.toml`; includes stay inside it.
pub fn collect_files(project: &Path, inputs: &[PathBuf]) -> Result<Files, String> {
    let mut seen = BTreeSet::new();
    let mut files = Files::default();
    for input in inputs {
        if input.is_dir() {
            walk(input, &mut seen, &mut files.read)?;
        } else if input.is_file() {
            follow(input, project, parent(input), &mut seen, &mut files)?;
        } else {
            return Err(format!(
                "{} does not exist. Give a .tex file or a folder.",
                input.display()
            ));
        }
    }
    Ok(files)
}

fn parent(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

fn push(
    path: &Path,
    seen: &mut BTreeSet<PathBuf>,
    order: &mut Vec<PathBuf>,
) -> Result<bool, String> {
    let canon = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !seen.insert(canon) {
        return Ok(false);
    }
    if order.len() >= MAX_FILES {
        return Err(format!(
            "More than {MAX_FILES} files. Give a smaller folder."
        ));
    }
    order.push(path.to_path_buf());
    Ok(true)
}

fn follow(
    file: &Path,
    project: &Path,
    root: &Path,
    seen: &mut BTreeSet<PathBuf>,
    files: &mut Files,
) -> Result<(), String> {
    if !push(file, seen, &mut files.read)? {
        return Ok(());
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    for include in scan::includes(&text) {
        match scan::resolve_include(project, root, parent(file), &include) {
            Some(p) => follow(&p, project, root, seen, files)?,
            None if scan::may_hold_marks(&include) => {
                files.unread.push((file.to_path_buf(), include));
            }
            None => {}
        }
    }
    Ok(())
}

fn walk(dir: &Path, seen: &mut BTreeSet<PathBuf>, order: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if !name.starts_with('.') && name != "target" && name != "node_modules" {
                walk(&path, seen, order)?;
            }
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("tex"))
        {
            push(&path, seen, order)?;
        }
    }
    Ok(())
}

/// Ignores what does not change the number a reader sees: spaces, `$`, `\%`, `\,`, braces and
/// font commands such as `\textbf`. `\pm` equals `±` and `−` (U+2212) equals `-`.
fn normalize(s: &str) -> String {
    const FONTS: [&str; 10] = [
        "\\textbf{",
        "\\mathbf{",
        "\\boldsymbol{",
        "\\bm{",
        "\\underline{",
        "\\emph{",
        "\\textit{",
        "\\mathrm{",
        "\\num{",
        "\\bfseries",
    ];
    let mut s = s
        .replace("\\%", "")
        .replace("\\,", "")
        .replace("\\pm", "±")
        .replace('−', "-");
    for font in FONTS {
        s = s.replace(font, "");
    }
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '$' | '%' | '{' | '}'))
        .collect()
}

/// Whether two texts are the same numbers, written differently: `1,234,567` and `1234567`,
/// `1e-5` and `0.00001`.
fn same_number(expected: &str, found: &str) -> bool {
    let numbers = |s: &str| -> Option<Vec<f64>> {
        normalize(s)
            .split('±')
            .map(|part| {
                ungrouped(part)
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
            })
            .collect()
    };
    match (numbers(expected), numbers(found)) {
        (Some(a), Some(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(&b)
                    .all(|(a, b)| (a - b).abs() <= f64::EPSILON * a.abs().max(b.abs()))
        }
        _ => false,
    }
}

/// `1,234,567.5` without its thousands separators; anything else as it is.
fn ungrouped(s: &str) -> String {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let whole = s.split_once('.').map_or(s, |(w, _)| w);
    let mut groups = whole.trim_start_matches('-').split(',');
    let first = groups.next().unwrap_or("");
    let grouped = digits(first) && first.len() <= 3 && groups.all(|g| g.len() == 3 && digits(g));
    if grouped {
        s.replace(',', "")
    } else {
        s.to_string()
    }
}

/// `value` with its number (or the two of `mean ± std`) replaced and everything around it, such
/// as `\textbf{..}` or `\%`, kept. When it is not clear what to replace, `expected` and the
/// trailing percent sign.
fn rewrite(value: &str, expected: &str) -> String {
    let new: Vec<&str> = expected.split(" ± ").collect();
    let mut old = Vec::new();
    let mut start = None;
    for (i, c) in value.char_indices().chain([(value.len(), ' ')]) {
        let part = c.is_ascii_digit() || c == '.' || (start.is_none() && matches!(c, '-' | '−'));
        match (part, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                old.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    let mut out = value.to_string();
    if old.len() == new.len() {
        for (span, n) in old.into_iter().zip(new).rev() {
            out.replace_range(span, n);
        }
        if normalize(&out) == normalize(expected) {
            return out;
        }
    }
    let percent = ["\\%", "%"]
        .into_iter()
        .find(|s| value.trim_end().ends_with(s))
        .unwrap_or("");
    format!("{expected}{percent}")
}

enum Verdict {
    Ok,
    Stale { expected: String },
    Unknown(String),
    NoKey,
}

/// True when `path` is `runs.N...` and another run in the export has the same name, or the
/// same params apart from seeds. Then the number may be one run picked out of several seeds.
pub(crate) fn is_one_of_several_seeds(data: &Value, path: &str) -> bool {
    let mut parts = path.split('.');
    let (Some("runs"), Some(idx)) = (parts.next(), parts.next()) else {
        return false;
    };
    let (Ok(i), Some(runs)) = (
        idx.parse::<usize>(),
        data.get("runs").and_then(Value::as_array),
    ) else {
        return false;
    };
    let Some(me) = runs.get(i) else { return false };
    let name = me.get("name").and_then(Value::as_str).unwrap_or("");
    let params = without_seeds(me);
    runs.iter().enumerate().any(|(j, other)| {
        j != i
            && ((!name.is_empty() && other.get("name").and_then(Value::as_str) == Some(name))
                || (!params.is_empty() && without_seeds(other) == params))
    })
}

fn without_seeds(run: &Value) -> Vec<(String, String)> {
    let mut v: Vec<_> = run
        .get("params")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, _)| !k.to_ascii_lowercase().contains("seed"))
        .map(|(k, v)| (k.clone(), v.to_string()))
        .collect();
    v.sort();
    v
}

pub(crate) struct Results<'a> {
    config: &'a Config,
    files: HashMap<PathBuf, Result<Value, String>>,
}

impl Results<'_> {
    /// A message when the mark is bound to one run out of several seeds.
    fn seed_note(&mut self, mark: &Mark) -> Option<String> {
        let b = self.config.binding(&mark.key)?;
        let path = self.config.root.join(&b.source);
        let data = self
            .files
            .entry(path.clone())
            .or_insert_with(|| source::load(&path));
        let data = data.as_ref().ok()?;
        is_one_of_several_seeds(data, &b.path).then(|| {
            format!(
                "\\pl{{{}}} is bound to one run ({}) but the results hold other runs that differ only by seed. Bind to a mean over seeds, or the number may be best-of-N.",
                mark.key, b.path
            )
        })
    }

    /// The number a bound key has in the results, if it can be read as one.
    fn number(&mut self, key: &str) -> Option<f64> {
        let b = self.config.binding(key)?;
        let path = self.config.root.join(&b.source);
        let data = self
            .files
            .entry(path.clone())
            .or_insert_with(|| source::load(&path));
        let v = source::lookup(data.as_ref().ok()?, &b.path).ok()?;
        crate::format::number(v).ok()
    }

    fn judge(&mut self, mark: &Mark) -> Verdict {
        let Some(b) = self.config.binding(&mark.key) else {
            return Verdict::NoKey;
        };
        let path = self.config.root.join(&b.source);
        let data = self
            .files
            .entry(path.clone())
            .or_insert_with(|| source::load(&path));
        let rendered = data.as_ref().map_err(Clone::clone).and_then(|v| {
            let at = |e: String| format!("{} at {:?}: {e}", b.source.display(), b.path);
            if b.mean_std {
                let col = source::column(v, &b.path).map_err(at)?;
                return crate::format::render_mean_std(b.format, &col).map_err(at);
            }
            let v =
                source::lookup(v, &b.path).map_err(|e| format!("{}: {e}", b.source.display()))?;
            b.format.render(v).map_err(at)
        });
        match rendered {
            Err(why) => Verdict::Unknown(why),
            Ok(expected) if normalize(&expected) == normalize(&mark.value) => Verdict::Ok,
            Ok(expected) if same_number(&expected, &mark.value) => Verdict::Ok,
            Ok(expected) => Verdict::Stale { expected },
        }
    }
}

pub fn check_files(config: &Config, files: &[PathBuf]) -> Result<Vec<Finding>, String> {
    let mut results = Results {
        config,
        files: HashMap::new(),
    };
    let mut out = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let marks = scan::marks(&text);
        for s in crate::best::stale_best(&text, &marks, |k| results.number(k)) {
            let mark = &marks[s.mark];
            out.push(Finding {
                tool: "paperlock",
                file: file.clone(),
                line: mark.line,
                severity: Rule::StaleBest.severity(),
                fix_hint: Rule::StaleBest.fix_hint(),
                docs_url: Rule::StaleBest.docs_url(),
                rule: Rule::StaleBest,
                key: mark.key.clone(),
                found: mark.value.clone(),
                expected: None,
                message: s.message,
            });
        }
        for mark in marks {
            if let Some(message) = results.seed_note(&mark) {
                out.push(Finding {
                    tool: "paperlock",
                    file: file.clone(),
                    line: mark.line,
                    severity: Rule::SingleSeed.severity(),
                    fix_hint: Rule::SingleSeed.fix_hint(),
                    docs_url: Rule::SingleSeed.docs_url(),
                    rule: Rule::SingleSeed,
                    key: mark.key.clone(),
                    found: mark.value.clone(),
                    expected: None,
                    message,
                });
            }
            let (rule, expected, message) = match results.judge(&mark) {
                Verdict::Ok => continue,
                Verdict::Stale { expected } => (
                    Rule::StaleNumber,
                    Some(expected.clone()),
                    format!(
                        "\\pl{{{}}} says {} but the results say {expected}. Run `paperlock fix`.",
                        mark.key, mark.value
                    ),
                ),
                Verdict::Unknown(why) => (
                    Rule::Unverifiable,
                    None,
                    format!("Cannot check \\pl{{{}}}: {why}.", mark.key),
                ),
                Verdict::NoKey => (
                    Rule::UnknownKey,
                    None,
                    format!(
                        "\\pl{{{}}} has no [[bind]] in paperlock.toml. Add one or remove the mark.",
                        mark.key
                    ),
                ),
            };
            out.push(Finding {
                tool: "paperlock",
                file: file.clone(),
                line: mark.line,
                severity: rule.severity(),
                fix_hint: rule.fix_hint(),
                docs_url: rule.docs_url(),
                rule,
                key: mark.key,
                found: mark.value,
                expected,
                message,
            });
        }
    }
    Ok(out)
}

/// How many `\pl` marks the files hold.
pub fn count_marks(files: &[PathBuf]) -> Result<usize, String> {
    let mut n = 0;
    for file in files {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        n += scan::marks(&text).len();
    }
    Ok(n)
}

/// Rewrites every stale number in place. Returns how many were changed.
pub fn fix_files(config: &Config, files: &[PathBuf]) -> Result<usize, String> {
    let mut results = Results {
        config,
        files: HashMap::new(),
    };
    let mut changed = 0;
    for file in files {
        let mut text =
            std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut edits = Vec::new();
        for mark in scan::marks(&text) {
            if let Verdict::Stale { expected } = results.judge(&mark) {
                let new = rewrite(&mark.value, &expected);
                edits.push((mark.value_span, new));
            }
        }
        if edits.is_empty() {
            continue;
        }
        changed += edits.len();
        for (span, new) in edits.into_iter().rev() {
            text.replace_range(span, &new);
        }
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_keeps_what_surrounds_the_number() {
        for (value, expected, want) in [
            ("90.5", "91.2", "91.2"),
            ("\\textbf{90.5}", "91.2", "\\textbf{91.2}"),
            ("$90.5$\\,\\%", "91.2", "$91.2$\\,\\%"),
            ("$-0.5$", "-0.6", "$-0.6$"),
            ("−0.5", "0.6", "0.6"),
            ("$90.5 \\pm 0.4$", "91.2 ± 0.3", "$91.2 \\pm 0.3$"),
            ("90.5\\%", "BERT", "BERT\\%"),
            ("1e-5", "2e-05", "2e-05"),
        ] {
            assert_eq!(rewrite(value, expected), want, "{value}");
        }
    }

    #[test]
    fn fonts_and_the_minus_sign_do_not_make_a_number_stale() {
        assert_eq!(normalize("\\textbf{−0.5}\\%"), normalize("-0.5"));
        assert_ne!(normalize("\\textbf{0.5}"), normalize("-0.5"));
    }
}

#[cfg(test)]
mod same_number_tests {
    use super::same_number;

    #[test]
    fn numbers_are_compared_by_value() {
        for found in [
            "1,234,567",
            "1{,}234{,}567",
            "1\\,234\\,567",
            "$1{,}234{,}567$",
        ] {
            assert!(same_number("1234567", found), "{found}");
        }
        assert!(same_number("0.00001", "1e-5"));
        assert!(same_number("1234 ± 5", "1,234 $\\pm$ 5"));
        assert!(!same_number("1234567", "1,234,568"));
        assert!(!same_number("12", "1,2"));
        assert!(!same_number("91.2", "91.3"));
    }
}
