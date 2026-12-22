//! paperlock: check that the numbers written in a LaTeX paper match the latest results.
//!
//! The paper marks each number it takes from an experiment with `\pl{key}{value}`.
//! `paperlock.toml` says where each key comes from (a JSON or CSV file and a path inside
//! it) and how to print it. `check` reports every number that differs; `fix` rewrites them.
//! No network, no model: the verdict is a string comparison against the file.

pub mod best;
pub mod bind;
pub mod check;
pub mod config;
pub mod diff;
pub mod figure;
pub mod format;
pub mod import;
pub mod sarif;
pub mod scan;
pub mod source;

pub use check::{Finding, Rule, Severity, check_files, fix_files};
pub use config::Config;
