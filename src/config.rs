//! `paperlock.toml`: which result each key in the paper comes from.

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::format::Format;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    bind: Vec<RawBind>,
    #[serde(default)]
    figure: Vec<RawFigure>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFigure {
    file: String,
    source: String,
    #[serde(default)]
    run: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBind {
    key: String,
    source: String,
    path: String,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    stat: Option<String>,
}

/// One number the paper takes from a results file.
#[derive(Debug, Clone)]
pub struct Binding {
    pub key: String,
    /// Source file, relative to the project root.
    pub source: PathBuf,
    /// Dotted path inside the file, for example `test.accuracy` or `2.acc`.
    pub path: String,
    pub format: Format,
    /// `mean_std`: `path` names a column and the paper shows `mean ± std` over its rows.
    pub mean_std: bool,
}

/// A figure produced from a results file: paperlock records both and notices when the run changes.
#[derive(Debug, Clone)]
pub struct Figure {
    /// The figure file, relative to the project root.
    pub file: PathBuf,
    /// The results file the figure was drawn from, relative to the project root.
    pub source: PathBuf,
    /// Optional dotted path inside `source` that holds the run id.
    pub run: Option<String>,
    /// Line of this entry in `paperlock.toml`.
    pub line: usize,
}

#[derive(Debug)]
pub struct Config {
    /// The folder that holds `paperlock.toml`; sources are read from inside it.
    pub root: PathBuf,
    pub bindings: Vec<Binding>,
    pub figures: Vec<Figure>,
}

fn inside(p: &str) -> Option<PathBuf> {
    let path = PathBuf::from(p);
    let bad = path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)));
    (!bad && !p.is_empty()).then_some(path)
}

impl Config {
    pub fn parse(root: &Path, text: &str) -> Result<Self, String> {
        let raw: Raw = toml::from_str(text).map_err(|e| format!("paperlock.toml: {e}"))?;
        let mut bindings: Vec<Binding> = Vec::new();
        for b in raw.bind {
            if b.key.is_empty()
                || b.key
                    .chars()
                    .any(|c| c.is_whitespace() || "{}\\%".contains(c))
            {
                return Err(format!(
                    "paperlock.toml: key {:?} must not be empty or contain spaces, braces, backslashes or %.",
                    b.key
                ));
            }
            if bindings.iter().any(|x| x.key == b.key) {
                return Err(format!(
                    "paperlock.toml: key {:?} is bound twice. Keep one.",
                    b.key
                ));
            }
            let source = PathBuf::from(&b.source);
            if source.is_absolute()
                || source
                    .components()
                    .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
            {
                return Err(format!(
                    "paperlock.toml: source {:?} must be a relative path inside the project.",
                    b.source
                ));
            }
            let format = match b.format.as_deref() {
                None => Format::Raw,
                Some(f) => Format::parse(f)?,
            };
            let mean_std = match b.stat.as_deref() {
                None => false,
                Some("mean_std") => true,
                Some(s) => {
                    return Err(format!(
                        "paperlock.toml: stat {s:?} is not known. Use \"mean_std\" or remove it."
                    ));
                }
            };
            bindings.push(Binding {
                key: b.key,
                source,
                path: b.path,
                format,
                mean_std,
            });
        }
        let mut figures: Vec<Figure> = Vec::new();
        for f in raw.figure {
            let (Some(file), Some(source)) = (inside(&f.file), inside(&f.source)) else {
                return Err(format!(
                    "paperlock.toml: figure {:?} and its source must be relative paths inside the project.",
                    f.file
                ));
            };
            if figures.iter().any(|x| x.file == file) {
                return Err(format!(
                    "paperlock.toml: figure {:?} is listed twice. Keep one.",
                    f.file
                ));
            }
            let line = text
                .lines()
                .position(|l| l.contains(&f.file))
                .map_or(1, |i| i + 1);
            figures.push(Figure {
                file,
                source,
                run: f.run,
                line,
            });
        }
        Ok(Self {
            root: root.to_path_buf(),
            bindings,
            figures,
        })
    }

    /// Reads `paperlock.toml` from `dir` or the nearest parent folder that has one.
    pub fn discover(dir: &Path) -> Result<Self, String> {
        let start = dir
            .canonicalize()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        for d in start.ancestors() {
            let file = d.join("paperlock.toml");
            if file.is_file() {
                let text = std::fs::read_to_string(&file)
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                return Self::parse(d, &text);
            }
        }
        Err("No paperlock.toml found. Create one next to your paper; see the README.".into())
    }

    pub fn binding(&self, key: &str) -> Option<&Binding> {
        self.bindings.iter().find(|b| b.key == key)
    }
}
