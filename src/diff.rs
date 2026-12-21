//! `paperlock diff`: which bound numbers and figures changed since a git ref or an older lock.
//!
//! Compares the current `paperlock.lock` with an earlier one. Reads the earlier one from a
//! file, or from git with `git show <ref>:./paperlock.lock`. No network.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

use crate::figure::{LOCK_FILE, Lock, read_lock};

/// One difference between two lock files.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Change {
    /// `number` or `figure`.
    pub kind: &'static str,
    /// `changed`, `added` or `removed`.
    pub change: &'static str,
    pub key: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

fn parse(text: &str, what: &str) -> Result<Lock, String> {
    toml::from_str(text).map_err(|e| format!("{what}: {e}"))
}

fn old_lock(root: &Path, since: &str) -> Result<Lock, String> {
    let as_file = Path::new(since);
    if as_file.is_file() {
        let text = std::fs::read_to_string(as_file).map_err(|e| format!("{since}: {e}"))?;
        return parse(&text, since);
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .arg("show")
        .arg(format!("{since}:./{LOCK_FILE}"))
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{since} is not a lock file, and git has no {LOCK_FILE} at that ref. Give a tag, \
             branch or commit that has one (run `paperlock lock` and commit it), or the path of an older lock."
        ));
    }
    parse(&String::from_utf8_lossy(&out.stdout), since)
}

fn compare<T: PartialEq>(
    kind: &'static str,
    old: &std::collections::BTreeMap<String, T>,
    new: &std::collections::BTreeMap<String, T>,
    show: impl Fn(&T) -> String,
    out: &mut Vec<Change>,
) {
    for (key, o) in old {
        match new.get(key) {
            None => out.push(Change {
                kind,
                change: "removed",
                key: key.clone(),
                old: Some(show(o)),
                new: None,
            }),
            Some(n) if n != o => out.push(Change {
                kind,
                change: "changed",
                key: key.clone(),
                old: Some(show(o)),
                new: Some(show(n)),
            }),
            Some(_) => {}
        }
    }
    for (key, n) in new {
        if !old.contains_key(key) {
            out.push(Change {
                kind,
                change: "added",
                key: key.clone(),
                old: None,
                new: Some(show(n)),
            });
        }
    }
}

/// Differences between two locks: numbers first, then figures.
pub fn between(old: &Lock, new: &Lock) -> Vec<Change> {
    let mut out = Vec::new();
    compare("number", &old.number, &new.number, Clone::clone, &mut out);
    compare(
        "figure",
        &old.figure,
        &new.figure,
        |e| {
            let run = e
                .run
                .as_deref()
                .map_or(String::new(), |r| format!(" run {r}"));
            format!(
                "figure {} results {}{run}",
                e.figure_sha256.get(..8).unwrap_or(&e.figure_sha256),
                e.source_sha256.get(..8).unwrap_or(&e.source_sha256)
            )
        },
        &mut out,
    );
    out
}

/// Differences between the lock at `since` and the current `paperlock.lock` in `root`.
pub fn since(root: &Path, since: &str) -> Result<Vec<Change>, String> {
    let old = old_lock(root, since)?;
    if !root.join(LOCK_FILE).is_file() {
        return Err(format!("No {LOCK_FILE} here. Run `paperlock lock` first."));
    }
    Ok(between(&old, &read_lock(root)?))
}

pub fn print(changes: &[Change]) {
    for c in changes {
        let old = c.old.as_deref().unwrap_or("-");
        let new = c.new.as_deref().unwrap_or("-");
        println!("{}  {}  {}: {old} -> {new}", c.kind, c.change, c.key);
    }
    if changes.is_empty() {
        println!("No numbers or figures changed.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock(numbers: &[(&str, &str)]) -> Lock {
        Lock {
            number: numbers
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            ..Lock::default()
        }
    }

    #[test]
    fn reports_changed_added_removed() {
        let old = lock(&[("acc", "90.5"), ("f1", "80"), ("gone", "1")]);
        let new = lock(&[("acc", "91.2"), ("f1", "80"), ("fresh", "7")]);
        let c = between(&old, &new);
        let got: Vec<_> = c.iter().map(|c| (c.change, c.key.as_str())).collect();
        assert_eq!(
            got,
            [("changed", "acc"), ("removed", "gone"), ("added", "fresh")]
        );
        assert_eq!(c[0].old.as_deref(), Some("90.5"));
        assert_eq!(c[0].new.as_deref(), Some("91.2"));
    }

    #[test]
    fn same_locks_have_no_changes() {
        let l = lock(&[("acc", "90.5")]);
        assert_eq!(between(&l, &lock(&[("acc", "90.5")])).len(), 0);
    }
}
