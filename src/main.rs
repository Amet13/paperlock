use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use paperlock::{Config, Finding, Severity, check, check_files, fix_files};

/// Keep the numbers in your LaTeX paper in step with your experiment results.
#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Exit codes: 0 nothing to report, 1 findings, 2 the tool could not run."
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum FailOn {
    /// Any finding fails.
    Warning,
    /// Only errors fail.
    Error,
    /// Findings never fail the run.
    Never,
}

#[derive(Subcommand)]
enum Cmd {
    /// Report every number in the paper that differs from the results.
    Check {
        /// A main .tex file (its \input files are followed) or a folder. Default: the current folder.
        paths: Vec<PathBuf>,
        /// Print findings as JSON.
        #[arg(long)]
        json: bool,
        /// Also write findings to FILE as SARIF 2.1.0 (GitHub code-scanning annotations).
        #[arg(long, value_name = "FILE")]
        sarif: Option<PathBuf>,
        /// Which findings give exit code 1: `warning` (any finding, the default), `error`, or `never`.
        #[arg(long, value_enum, default_value = "warning")]
        fail_on: FailOn,
    },
    /// Record each [[figure]] with the results it was drawn from, in paperlock.lock.
    Lock {
        /// A folder at or below the one that holds paperlock.toml. Default: the current folder.
        path: Option<PathBuf>,
    },
    /// List the numbers and figures that changed since a git ref or an older paperlock.lock.
    Diff {
        /// A git tag, branch or commit, or the path of an older paperlock.lock.
        since: String,
        /// A folder at or below the one that holds paperlock.toml. Default: the current folder.
        path: Option<PathBuf>,
        /// Print the changes as JSON.
        #[arg(long)]
        json: bool,
        /// Exit with code 1 when anything changed.
        #[arg(long)]
        fail_on_change: bool,
    },
    /// Turn a Weights & Biases or `MLflow` export (.json or .csv) into a results file to bind to.
    Import {
        /// The exported file.
        file: PathBuf,
        /// Write the results here instead of printing them.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Find numbers in the paper that are in the results, and wrap them in \pl.
    Bind {
        /// The main .tex file.
        paper: PathBuf,
        /// Results files (.json or .csv) to look the numbers up in.
        #[arg(required = true)]
        results: Vec<PathBuf>,
        /// Write the marks and the [[bind]] entries. Without it, only show them.
        #[arg(long)]
        apply: bool,
    },
    /// Rewrite every stale number in place.
    Fix { paths: Vec<PathBuf> },
    /// Print the LaTeX definition of \pl for your preamble.
    Sty,
}

const STY: &str = "% paperlock: \\pl{key}{value} prints value. paperlock checks it against your results.\n\\newcommand{\\pl}[2]{#2}\n";

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("paperlock: {e}");
            ExitCode::from(2)
        }
    }
}

fn setup(paths: Vec<PathBuf>) -> Result<(Config, check::Files), String> {
    let paths = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths
    };
    let first = &paths[0];
    let dir = if first.is_dir() {
        first.clone()
    } else {
        first.parent().map(PathBuf::from).unwrap_or_default()
    };
    let dir = if dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        dir
    };
    if let Some(missing) = paths.iter().find(|p| !p.exists()) {
        return Err(format!(
            "{} does not exist. Give a .tex file or a folder.",
            missing.display()
        ));
    }
    let config = Config::discover(&dir)?;
    let files = check::collect_files(&config.root, &paths)?;
    Ok((config, files))
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Cmd::Sty => {
            print!("{STY}");
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Lock { path } => {
            let dir = path.unwrap_or_else(|| PathBuf::from("."));
            let config = Config::discover(&dir)?;
            let files =
                check::collect_files(&config.root, std::slice::from_ref(&config.root))?.read;
            let n = paperlock::figure::lock(&config, &files)?;
            println!(
                "Recorded {n} figure(s) in {}.",
                paperlock::figure::LOCK_FILE
            );
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Bind {
            paper,
            results,
            apply,
        } => run_bind(&paper, &results, apply),
        Cmd::Diff {
            since,
            path,
            json,
            fail_on_change,
        } => run_diff(&since, path, json, fail_on_change),
        Cmd::Import { file, out } => {
            let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let ext = file
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            let v = paperlock::import::import(&bytes, ext)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            match out {
                Some(p) => {
                    std::fs::write(&p, format!("{text}\n"))
                        .map_err(|e| format!("{}: {e}", p.display()))?;
                    println!("Wrote {}.", p.display());
                }
                None => println!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Check {
            paths,
            json,
            sarif,
            fail_on,
        } => {
            let (config, files) = setup(paths)?;
            let mut findings = check_files(&config, &files.read)?;
            findings.extend(files.unread());
            let marks = check::count_marks(&files.read)?;
            findings.extend(paperlock::figure::check(&config)?);
            if let Some(p) = sarif {
                let log = paperlock::sarif::log(&findings);
                let text = serde_json::to_string_pretty(&log).map_err(|e| e.to_string())?;
                std::fs::write(&p, format!("{text}\n"))
                    .map_err(|e| format!("{}: {e}", p.display()))?;
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&findings).map_err(|e| e.to_string())?
                );
            } else {
                print_text(&findings, marks);
            }
            let failing = match fail_on {
                FailOn::Never => false,
                FailOn::Warning => !findings.is_empty(),
                FailOn::Error => findings.iter().any(|f| f.severity == Severity::Error),
            };
            Ok(if failing {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        Cmd::Fix { paths } => {
            let (config, files) = setup(paths)?;
            let n = fix_files(&config, &files.read)?;
            println!("Updated {n} number(s).");
            let mut left = check_files(&config, &files.read)?;
            left.extend(files.unread());
            print_text(&left, check::count_marks(&files.read)?);
            Ok(if left.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
    }
}

fn run_bind(paper: &Path, results: &[PathBuf], apply: bool) -> Result<ExitCode, String> {
    let plan = paperlock::bind::plan(paper, results)?;
    print!("{}", plan.report);
    if apply {
        paperlock::bind::apply(&plan)?;
    }
    let verb = if apply { "Wrapped" } else { "Would wrap" };
    println!(
        "{verb} {} number(s); left {} ambiguous.{}",
        plan.wrapped,
        plan.ambiguous,
        if apply || plan.wrapped == 0 {
            ""
        } else {
            " Run again with --apply to write this."
        }
    );
    Ok(ExitCode::SUCCESS)
}

fn run_diff(
    since: &str,
    path: Option<PathBuf>,
    json: bool,
    fail_on_change: bool,
) -> Result<ExitCode, String> {
    let dir = path.unwrap_or_else(|| PathBuf::from("."));
    let config = Config::discover(&dir)?;
    let changes = paperlock::diff::since(&config.root, since)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&changes).map_err(|e| e.to_string())?
        );
    } else {
        paperlock::diff::print(&changes);
    }
    Ok(if fail_on_change && !changes.is_empty() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn print_text(findings: &[Finding], marks: usize) {
    for f in findings {
        println!(
            "{}:{}  {}  {}",
            paperlock::check::slashed(&f.file),
            f.line,
            f.rule.id(),
            f.message
        );
    }
    if marks == 0 {
        println!(
            "Nothing was checked: no \\pl{{key}}{{value}} marks found. Wrap a number in one; see the README."
        );
    } else if findings.is_empty() {
        println!("Every number matches the results ({marks} checked).");
    }
}
