//! Comparing the numbers in the paper with the results files.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::config::Config;
use crate::scan::{self, Mark};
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
}

pub use pipeline_core::Severity;

impl Rule {
    pub fn severity(self) -> Severity {
        match self {
            Self::StaleNumber | Self::UnknownKey | Self::StaleFigure | Self::MissingFigure => {
                Severity::Error
            }
            Self::Unverifiable | Self::UnlockedFigure | Self::SingleSeed | Self::StaleBest => {
                Severity::Warning
            }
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
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// Always `paperlock` (the shared finding format names the tool).
    pub tool: &'static str,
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

/// The files to scan: a file and everything it `\input`s, or every `.tex` file in a folder.
pub fn collect_files(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for input in inputs {
        if input.is_dir() {
            walk(input, &mut seen, &mut order)?;
        } else if input.is_file() {
            let root = input
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            follow(input, root, &mut seen, &mut order)?;
        } else {
            return Err(format!(
                "{} does not exist. Give a .tex file or a folder.",
                input.display()
            ));
        }
    }
    Ok(order)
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
    root: &Path,
    seen: &mut BTreeSet<PathBuf>,
    order: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !push(file, seen, order)? {
        return Ok(());
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    for name in scan::includes(&text) {
        if let Some(p) = scan::resolve_include(root, &name) {
            follow(&p, root, seen, order)?;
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

/// Ignores what LaTeX typesets the same: spaces, `$`, `\%`, `\,`; `\pm` equals `±`.
fn normalize(s: &str) -> String {
    s.replace("\\%", "")
        .replace("\\,", "")
        .replace("\\pm", "±")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '$' && *c != '%')
        .collect()
}

enum Verdict {
    Ok,
    Stale { expected: String },
    Unknown(String),
    NoKey,
}

/// True when `path` is `runs.N...` and another run in the export has the same name, or the
/// same params apart from seeds. Then the number may be one run picked out of several seeds.
fn is_one_of_several_seeds(data: &Value, path: &str) -> bool {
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
                // Keep a trailing percent sign the author wrote.
                let suffix = ["\\%", "%"]
                    .into_iter()
                    .find(|s| mark.value.trim_end().ends_with(s))
                    .unwrap_or("");
                edits.push((mark.value_span, format!("{expected}{suffix}")));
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
