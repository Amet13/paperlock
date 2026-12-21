//! Figure binding: record each figure with the results it was drawn from, and report a figure
//! whose results changed afterwards.
//!
//! `paperlock lock` writes `paperlock.lock` next to `paperlock.toml`. It stores the SHA-256 of
//! the figure file, the SHA-256 of its results file and, when `run` is set, the run id. `check`
//! compares those records with the files on disk. No network, no guessing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::check::{Finding, Rule};
use crate::config::{Config, Figure};
use crate::source;

/// Name of the record file, next to `paperlock.toml`.
pub const LOCK_FILE: &str = "paperlock.lock";

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    #[serde(default)]
    pub figure: BTreeMap<String, Entry>,
    /// Every `\pl{key}{value}` in the paper when `lock` ran: key to the value as printed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub number: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub figure_sha256: String,
    pub source_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

fn key(file: &Path) -> String {
    file.to_string_lossy().replace('\\', "/")
}

fn sha256(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let digest = Sha256::digest(&bytes);
    Ok(digest.iter().fold(String::new(), |mut acc, b| {
        use std::fmt::Write;
        let _ = write!(acc, "{b:02x}");
        acc
    }))
}

fn short(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

pub fn read_lock(root: &Path) -> Result<Lock, String> {
    let path = root.join(LOCK_FILE);
    if !path.is_file() {
        return Ok(Lock::default());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{LOCK_FILE}: {e}"))
}

fn run_id(config: &Config, fig: &Figure) -> Result<Option<String>, String> {
    let Some(path) = &fig.run else {
        return Ok(None);
    };
    let data = source::load(&config.root.join(&fig.source))?;
    let v = source::lookup(&data, path).map_err(|e| format!("{}: {e}", fig.source.display()))?;
    Ok(Some(match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }))
}

fn entry(config: &Config, fig: &Figure) -> Result<Entry, String> {
    Ok(Entry {
        figure_sha256: sha256(&config.root.join(&fig.file))?,
        source_sha256: sha256(&config.root.join(&fig.source))?,
        run: run_id(config, fig)?,
    })
}

/// Records every listed figure and every marked number. Returns how many figures were written.
pub fn lock(config: &Config, files: &[PathBuf]) -> Result<usize, String> {
    let mut lock = Lock::default();
    for file in files {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        for mark in crate::scan::marks(&text) {
            let slot = lock.number.entry(mark.key).or_default();
            if slot.is_empty() {
                *slot = mark.value;
            } else if !slot.split(" | ").any(|v| v == mark.value) {
                slot.push_str(" | ");
                slot.push_str(&mark.value);
            }
        }
    }
    for fig in &config.figures {
        lock.figure.insert(key(&fig.file), entry(config, fig)?);
    }
    let text = toml::to_string_pretty(&lock).map_err(|e| e.to_string())?;
    let body = format!("# Written by `paperlock lock`. Commit it; do not edit it by hand.\n{text}");
    let path = config.root.join(LOCK_FILE);
    std::fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(lock.figure.len())
}

fn finding(
    fig: &Figure,
    rule: Rule,
    found: String,
    expected: Option<String>,
    message: String,
) -> Finding {
    Finding {
        tool: "paperlock",
        file: PathBuf::from("paperlock.toml"),
        line: fig.line,
        severity: rule.severity(),
        fix_hint: rule.fix_hint(),
        docs_url: rule.docs_url(),
        rule,
        key: key(&fig.file),
        found,
        expected,
        message,
    }
}

/// Compares every listed figure with its record.
pub fn check(config: &Config) -> Result<Vec<Finding>, String> {
    let lock = read_lock(&config.root)?;
    let mut out = Vec::new();
    for fig in &config.figures {
        let name = key(&fig.file);
        if !config.root.join(&fig.file).is_file() {
            out.push(finding(
                fig,
                Rule::MissingFigure,
                String::new(),
                None,
                format!("Figure {name} does not exist."),
            ));
            continue;
        }
        let now = match entry(config, fig) {
            Ok(e) => e,
            Err(why) => {
                out.push(finding(
                    fig,
                    Rule::Unverifiable,
                    String::new(),
                    None,
                    format!("Cannot check figure {name}: {why}."),
                ));
                continue;
            }
        };
        let Some(before) = lock.figure.get(&name) else {
            out.push(finding(
                fig,
                Rule::UnlockedFigure,
                short(&now.figure_sha256).to_string(),
                None,
                format!("Figure {name} has no record in {LOCK_FILE}."),
            ));
            continue;
        };
        if before.source_sha256 != now.source_sha256 || before.run != now.run {
            let run = match (&before.run, &now.run) {
                (Some(a), Some(b)) if a != b => format!(" (run {a} became run {b})"),
                _ => String::new(),
            };
            out.push(finding(
                fig,
                Rule::StaleFigure,
                short(&before.source_sha256).to_string(),
                Some(short(&now.source_sha256).to_string()),
                format!(
                    "Figure {name} was drawn from {} before it changed{run}. Redraw it, then run `paperlock lock`.",
                    fig.source.display()
                ),
            ));
        } else if before.figure_sha256 != now.figure_sha256 {
            out.push(finding(
                fig,
                Rule::UnlockedFigure,
                short(&now.figure_sha256).to_string(),
                Some(short(&before.figure_sha256).to_string()),
                format!("Figure {name} changed since it was recorded in {LOCK_FILE}."),
            ));
        }
    }
    Ok(out)
}
