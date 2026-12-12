use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use paperlock::{Config, Finding, check::collect_files, check_files, fix_files};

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

#[derive(Subcommand)]
enum Cmd {
    /// Report every number in the paper that differs from the results.
    Check {
        /// A main .tex file (its \input files are followed) or a folder. Default: the current folder.
        paths: Vec<PathBuf>,
        /// Print findings as JSON.
        #[arg(long)]
        json: bool,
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

fn setup(paths: Vec<PathBuf>) -> Result<(Config, Vec<PathBuf>), String> {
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
    let config = Config::discover(&dir)?;
    let files = collect_files(&paths)?;
    Ok((config, files))
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Cmd::Sty => {
            print!("{STY}");
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Check { paths, json } => {
            let (config, files) = setup(paths)?;
            let findings = check_files(&config, &files)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&findings).map_err(|e| e.to_string())?
                );
            } else {
                print_text(&findings);
            }
            Ok(if findings.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Cmd::Fix { paths } => {
            let (config, files) = setup(paths)?;
            let n = fix_files(&config, &files)?;
            println!("Updated {n} number(s).");
            let left = check_files(&config, &files)?;
            print_text(&left);
            Ok(if left.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
    }
}

fn print_text(findings: &[Finding]) {
    for f in findings {
        println!(
            "{}:{}  {}  {}",
            f.file.display(),
            f.line,
            f.rule.id(),
            f.message
        );
    }
    if findings.is_empty() {
        println!("Every number matches the results.");
    }
}
