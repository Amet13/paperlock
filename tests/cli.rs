use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn paperlock(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_paperlock"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn project(tex: &str, toml: &str, json: &str) -> tempdir::Dir {
    let d = tempdir::Dir::new();
    fs::write(d.path().join("main.tex"), tex).unwrap();
    fs::write(d.path().join("paperlock.toml"), toml).unwrap();
    fs::write(d.path().join("r.json"), json).unwrap();
    d
}

const TOML: &str = "[[bind]]\nkey='acc'\nsource='r.json'\npath='acc'\nformat='percent:1'\n";

/// A tiny temp folder (no extra dependency).
mod tempdir {
    use std::path::{Path, PathBuf};
    pub struct Dir(PathBuf);
    impl Dir {
        pub fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static N: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "paperlock-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn matching_number_passes() {
    let d = project("We get \\pl{acc}{91.2}\\%.\n", TOML, r#"{"acc": 0.9123}"#);
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn stale_number_is_reported_with_file_and_line() {
    let d = project(
        "line one\nWe get \\pl{acc}{90.0}\\%.\n",
        TOML,
        r#"{"acc": 0.9123}"#,
    );
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("main.tex:2  stale-number"), "{text}");
    assert!(text.contains("91.2"), "{text}");
}

#[test]
fn fix_rewrites_and_keeps_the_percent_sign() {
    let d = project(
        "We get \\pl{acc}{90.0}\\% and \\pl{acc}{91.2}\\%.\n",
        TOML,
        r#"{"acc": 0.9123}"#,
    );
    let out = paperlock(d.path(), &["fix", "main.tex"]);
    assert_eq!(out.status.code(), Some(0));
    let tex = fs::read_to_string(d.path().join("main.tex")).unwrap();
    assert_eq!(tex, "We get \\pl{acc}{91.2}\\% and \\pl{acc}{91.2}\\%.\n");
}

#[test]
fn missing_source_is_unknown_never_ok() {
    let d = project("\\pl{acc}{91.2}\n", TOML, r#"{"other": 1}"#);
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("unverifiable"));
}

#[test]
fn unknown_key_is_reported() {
    let d = project("\\pl{nope}{1}\n", TOML, r#"{"acc": 1}"#);
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("unknown-key"));
}

#[test]
fn json_output_and_no_config_is_exit_two() {
    let d = project("\\pl{acc}{1}\n", TOML, r#"{"acc": 0.5}"#);
    let out = paperlock(d.path(), &["check", "--json", "main.tex"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v[0]["rule"], "stale-number");
    assert_eq!(v[0]["expected"], "50.0");
    fs::remove_file(d.path().join("paperlock.toml")).unwrap();
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn source_cannot_leave_the_project() {
    let d = project(
        "\\pl{acc}{1}\n",
        "[[bind]]\nkey='acc'\nsource='../x.json'\npath='a'\n",
        "{}",
    );
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(2)
    );
}

#[test]
fn example_project_finds_the_stale_run() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/paper");
    let out = paperlock(&root, &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("sections/more.tex:1  stale-number"), "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
}

/// Checks one finding against `docs/schemas/finding-v1.schema.json`
/// (required fields, types, enum and rule-id pattern; no schema crate needed).
fn assert_finding_v1(f: &serde_json::Value) {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../docs/schemas/finding-v1.schema.json")).unwrap();
    for key in schema["required"].as_array().unwrap() {
        assert!(f.get(key.as_str().unwrap()).is_some(), "missing {key}");
    }
    let sev = f["severity"].as_str().unwrap();
    assert!(
        schema["properties"]["severity"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == sev)
    );
    assert_eq!(f["tool"], "paperlock");
    assert!(f["line"].as_u64().unwrap() >= 1);
    assert!(f["file"].is_string() && f["message"].is_string());
    let rule = f["rule"].as_str().unwrap();
    assert!(!rule.starts_with('-') && !rule.ends_with('-'));
    assert!(
        rule.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    );
    assert!(f["fix_hint"].is_string());
    assert!(f["docs_url"].as_str().unwrap().starts_with("https://"));
}

#[test]
fn json_findings_follow_finding_schema_v1() {
    let d = project(
        "\\pl{acc}{1}\n\\pl{nope}{2}\n\\pl{gone}{3}\n",
        &format!("{TOML}[[bind]]\nkey='gone'\nsource='missing.json'\npath='a'\n"),
        r#"{"acc": 0.5}"#,
    );
    let out = paperlock(d.path(), &["check", "--json", "main.tex"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let list = v.as_array().unwrap();
    assert_eq!(list.len(), 3);
    for f in list {
        assert_finding_v1(f);
    }
    assert_eq!(list[0]["severity"], "error");
    assert_eq!(list[2]["severity"], "warning");
}

#[test]
fn action_declares_the_shared_inputs() {
    let text =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("action.yml")).unwrap();
    for input in ["  path:", "  main:", "  json:", "  sarif:", "  fail-on:"] {
        assert!(text.contains(input), "action.yml misses input {input}");
    }
    assert!(text.contains("using: composite"));
}

#[test]
fn sarif_file_lists_the_findings() {
    let d = project("\\pl{acc}{1}\n", TOML, r#"{"acc": 0.5}"#);
    let out = paperlock(d.path(), &["check", "--sarif", "out.sarif", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value =
        serde_json::from_slice(&fs::read(d.path().join("out.sarif")).unwrap()).unwrap();
    assert_eq!(v["version"], "2.1.0");
    let r = &v["runs"][0]["results"][0];
    assert_eq!(r["ruleId"], "stale-number");
    assert_eq!(
        r["locations"][0]["physicalLocation"]["region"]["startLine"],
        1
    );
}

#[test]
fn fail_on_error_ignores_warnings_and_never_ignores_all() {
    let toml = format!("{TOML}[[bind]]\nkey='gone'\nsource='missing.json'\npath='a'\n");
    let d = project("\\pl{gone}{3}\n", &toml, r#"{"acc": 0.5}"#);
    // Only a warning (unverifiable): default fails, `error` passes.
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(1)
    );
    let ok = paperlock(d.path(), &["check", "--fail-on", "error", "main.tex"]);
    assert_eq!(ok.status.code(), Some(0));
    let d = project("\\pl{acc}{1}\n", TOML, r#"{"acc": 0.5}"#);
    let err = paperlock(d.path(), &["check", "--fail-on", "error", "main.tex"]);
    assert_eq!(err.status.code(), Some(1));
    let never = paperlock(d.path(), &["check", "--fail-on", "never", "main.tex"]);
    assert_eq!(never.status.code(), Some(0));
}

fn figure_project() -> tempdir::Dir {
    let toml = format!("{TOML}[[figure]]\nfile='fig.png'\nsource='r.json'\nrun='run'\n");
    let d = project(
        "\\pl{acc}{50.0}\\%\n",
        &toml,
        r#"{"acc": 0.5, "run": "r1"}"#,
    );
    fs::write(d.path().join("fig.png"), b"png-bytes").unwrap();
    d
}

#[test]
fn figure_is_unlocked_until_recorded_then_stale_when_the_run_changes() {
    let d = figure_project();
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("unlocked-figure"), "{text}");

    let lock = paperlock(d.path(), &["lock"]);
    assert_eq!(lock.status.code(), Some(0));
    assert!(d.path().join("paperlock.lock").is_file());
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(0)
    );

    fs::write(d.path().join("r.json"), r#"{"acc": 0.5, "run": "r2"}"#).unwrap();
    let out = paperlock(d.path(), &["check", "--json", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v[0]["rule"], "stale-figure");
    assert_finding_v1(&v[0]);
    assert!(
        v[0]["message"]
            .as_str()
            .unwrap()
            .contains("run r1 became run r2")
    );
}

#[test]
fn missing_figure_is_an_error() {
    let d = figure_project();
    fs::remove_file(d.path().join("fig.png")).unwrap();
    let out = paperlock(d.path(), &["check", "main.tex"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("missing-figure"), "{text}");
}

#[test]
fn import_turns_an_mlflow_csv_into_bindable_results() {
    let d = tempdir::Dir::new();
    fs::write(
        d.path().join("runs.csv"),
        "run_id,metrics.acc,params.lr\nr1,0.91,0.001\n",
    )
    .unwrap();
    let out = paperlock(d.path(), &["import", "runs.csv", "--out", "results.json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value =
        serde_json::from_slice(&fs::read(d.path().join("results.json")).unwrap()).unwrap();
    assert_eq!(v["runs"][0]["metrics"]["acc"], 0.91);
    // The imported file works as a bind source.
    fs::write(d.path().join("main.tex"), "\\pl{acc}{91.0}\\%\n").unwrap();
    fs::write(
        d.path().join("paperlock.toml"),
        "[[bind]]\nkey='acc'\nsource='results.json'\npath='runs.0.metrics.acc'\nformat='percent:1'\n",
    )
    .unwrap();
    let c = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(
        c.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&c.stdout)
    );
}

const SEED_RUNS: &str = r#"{"runs":[
{"id":"a","name":"base","metrics":{"acc":0.91},"params":{"lr":0.1,"seed":1}},
{"id":"b","name":"base","metrics":{"acc":0.88},"params":{"lr":0.1,"seed":2}},
{"id":"c","name":"base","metrics":{"acc":0.89},"params":{"lr":0.1,"seed":3}}],
"mean":{"acc":0.8933}}"#;

#[test]
fn single_run_binding_over_several_seeds_warns_once() {
    let toml =
        "[[bind]]\nkey='acc'\nsource='r.json'\npath='runs.0.metrics.acc'\nformat='percent:1'\n";
    let d = project("We get \\pl{acc}{91.0}\\%.\n", toml, SEED_RUNS);
    let out = paperlock(d.path(), &["check", "main.tex", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let list = v.as_array().or_else(|| v["findings"].as_array()).unwrap();
    assert_eq!(list.len(), 1, "{v}");
    assert_eq!(list[0]["rule"], "single-seed");
    assert_eq!(list[0]["severity"], "warning");
    assert_finding_v1(&list[0]);
}

#[test]
fn aggregate_binding_has_no_seed_finding() {
    let toml = "[[bind]]\nkey='acc'\nsource='r.json'\npath='mean.acc'\nformat='percent:1'\n";
    let d = project("We get \\pl{acc}{89.3}\\%.\n", toml, SEED_RUNS);
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn bold_cell_that_stopped_winning_is_reported() {
    let tex = "\\begin{tabular}{lc}\nA & \\textbf{\\pl{a}{91.2}} \\\\\nB & \\pl{b}{88.0}\n\\end{tabular}\n";
    let toml = "[[bind]]\nkey='a'\nsource='r.json'\npath='a'\nformat='fixed:1'\n[[bind]]\nkey='b'\nsource='r.json'\npath='b'\nformat='fixed:1'\n";
    let d = project(tex, toml, r#"{"a": 91.2, "b": 88.0}"#);
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(0)
    );
    fs::write(d.path().join("r.json"), r#"{"a": 91.2, "b": 92.0}"#).unwrap();
    let out = paperlock(d.path(), &["check", "main.tex", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let list = v.as_array().or_else(|| v["findings"].as_array()).unwrap();
    let rules: Vec<_> = list.iter().map(|f| f["rule"].as_str().unwrap()).collect();
    assert!(rules.contains(&"stale-best"), "{v}");
    let f = list.iter().find(|f| f["rule"] == "stale-best").unwrap();
    assert_eq!(f["severity"], "warning");
    assert_finding_v1(f);
}

#[test]
fn mean_std_bind_checks_and_fixes_both_numbers() {
    let d = project(
        "\\pl{s}{90.0 $\\pm$ 1.0}\\%\n",
        "[[bind]]\nkey='s'\nsource='r.csv'\npath='acc'\nformat='percent:1'\nstat='mean_std'\n",
        "",
    );
    std::fs::write(
        d.path().join("r.csv"),
        "seed,acc\n1,0.910\n2,0.915\n3,0.911\n",
    )
    .unwrap();
    let out = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("stale-number") && text.contains("91.2 ± 0.3"),
        "{text}"
    );
    assert_eq!(
        paperlock(d.path(), &["fix", "main.tex"]).status.code(),
        Some(0)
    );
    let fixed = std::fs::read_to_string(d.path().join("main.tex")).unwrap();
    assert_eq!(fixed, "\\pl{s}{91.2 $\\pm$ 0.3}\\%\n");
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(0)
    );
    // `\pm` in the paper is still fine.
    std::fs::write(d.path().join("main.tex"), "\\pl{s}{91.2 \\pm 0.3}\n").unwrap();
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(0)
    );
}

#[test]
fn unknown_stat_is_a_config_error() {
    let d = project(
        "\\pl{s}{1}\n",
        "[[bind]]\nkey='s'\nsource='r.csv'\npath='acc'\nstat='median'\n",
        "{}",
    );
    assert_eq!(
        paperlock(d.path(), &["check", "main.tex"]).status.code(),
        Some(2)
    );
}

#[test]
fn diff_lists_numbers_changed_since_older_lock() {
    let d = project("Acc \\pl{acc}{90.5}.\n", TOML, "{\"acc\": 0.905}");
    assert_eq!(paperlock(d.path(), &["lock"]).status.code(), Some(0));
    fs::copy(d.path().join("paperlock.lock"), d.path().join("old.lock")).unwrap();
    fs::write(
        d.path().join("main.tex"),
        "Acc \\pl{acc}{91.2}. \\pl{f1}{80}.\n",
    )
    .unwrap();
    assert_eq!(paperlock(d.path(), &["lock"]).status.code(), Some(0));

    let out = paperlock(d.path(), &["diff", "old.lock"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("number  changed  acc: 90.5 -> 91.2"),
        "{text}"
    );
    assert!(text.contains("number  added  f1: - -> 80"), "{text}");

    let out = paperlock(
        d.path(),
        &["diff", "old.lock", "--fail-on-change", "--json"],
    );
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v[0]["key"], "acc");

    let out = paperlock(d.path(), &["diff", "paperlock.lock", "--fail-on-change"]);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn diff_reads_a_git_ref() {
    let d = project("Acc \\pl{acc}{90.5}.\n", TOML, "{\"acc\": 0.905}");
    assert_eq!(paperlock(d.path(), &["lock"]).status.code(), Some(0));
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .current_dir(d.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "v1"]);
    git(&["tag", "v1"]);
    fs::write(d.path().join("main.tex"), "Acc \\pl{acc}{91.2}.\n").unwrap();
    assert_eq!(paperlock(d.path(), &["lock"]).status.code(), Some(0));
    let out = paperlock(d.path(), &["diff", "v1"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("acc: 90.5 -> 91.2"), "{text}");
    let out = paperlock(d.path(), &["diff", "nope"]);
    assert_eq!(out.status.code(), Some(2));
}

/// `check` on a project whose only stale number is where `tex` reaches it.
fn check_text(d: &tempdir::Dir) -> (Option<i32>, String) {
    let out = paperlock(d.path(), &["check", "main.tex"]);
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn every_way_to_include_a_file_is_followed() {
    for tex in [
        "\\input{sec/a}",
        "\\input sec/a",
        "\\input{\"sec/a.tex\"}",
        "\\include{sec/a}",
        "\\subfile{sec/a}",
        "\\import{sec/}{a}",
        "\\subimport*{sec}{a}",
    ] {
        let d = project(tex, TOML, r#"{"acc": 0.9123}"#);
        fs::create_dir(d.path().join("sec")).unwrap();
        fs::write(d.path().join("sec/a.tex"), "\\pl{acc}{10.0}").unwrap();
        let (code, text) = check_text(&d);
        assert_eq!(code, Some(1), "{tex}: {text}");
        assert!(text.contains("stale-number"), "{tex}: {text}");
    }
}

#[test]
fn an_include_that_is_not_found_is_reported_not_passed() {
    let d = project(
        "\\pl{acc}{91.2}\n\\input{../outside}\n\\input{glyphtounicode}\n\\input{main.bbl}",
        TOML,
        r#"{"acc": 0.9123}"#,
    );
    let (code, text) = check_text(&d);
    assert_eq!(code, Some(1), "{text}");
    assert_eq!(text.matches("unread-file").count(), 1, "{text}");
    assert!(
        text.contains("main.tex:2  unread-file  ../outside"),
        "{text}"
    );
    assert!(!text.contains("Every number"), "{text}");
}

#[test]
fn a_paper_without_marks_is_not_called_correct() {
    let d = project("We get 91.2\\%.", TOML, r#"{"acc": 0.9123}"#);
    let (code, text) = check_text(&d);
    assert_eq!(code, Some(0));
    assert!(text.starts_with("Nothing was checked"), "{text}");
}

#[test]
fn fix_keeps_the_formatting_around_a_number() {
    let d = project(
        "\\pl{acc}{\\textbf{10.0}} \\verb|x| \\pl{acc}{$10.0$\\,\\%}",
        TOML,
        r#"{"acc": 0.9123}"#,
    );
    assert_eq!(
        paperlock(d.path(), &["fix", "main.tex"]).status.code(),
        Some(0)
    );
    assert_eq!(
        fs::read_to_string(d.path().join("main.tex")).unwrap(),
        "\\pl{acc}{\\textbf{91.2}} \\verb|x| \\pl{acc}{$91.2$\\,\\%}"
    );
}

#[test]
fn bind_restores_the_example_paper_and_is_idempotent() {
    let d = tempdir::Dir::new();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/paper");
    for dir in ["results", "sections"] {
        fs::create_dir_all(d.path().join(dir)).unwrap();
    }
    // The example with its marks and paperlock.toml removed.
    for file in ["main.tex", "sections/more.tex"] {
        let mut text = fs::read_to_string(example.join(file)).unwrap();
        while let Some(at) = text
            .find("\\pl{")
            .filter(|at| !text[..*at].ends_with("command{"))
        {
            let value = at + text[at..].find("}{").unwrap() + 2;
            let end = value + text[value..].find('}').unwrap();
            text = format!("{}{}{}", &text[..at], &text[value..end], &text[end + 1..]);
        }
        fs::write(d.path().join(file), text).unwrap();
    }
    for file in ["metrics.json", "baselines.csv", "seeds.csv"] {
        fs::copy(
            example.join("results").join(file),
            d.path().join("results").join(file),
        )
        .unwrap();
    }
    let args = [
        "bind",
        "main.tex",
        "results/metrics.json",
        "results/baselines.csv",
        "results/seeds.csv",
        "--apply",
    ];
    let out = paperlock(d.path(), &args);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Wrapped 4 number(s)"), "{text}");
    let check = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(
        check.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let read = |f: &str| fs::read_to_string(d.path().join(f)).unwrap();
    let (tex, toml) = (read("main.tex"), read("paperlock.toml"));
    paperlock(d.path(), &args);
    assert_eq!((read("main.tex"), read("paperlock.toml")), (tex, toml));
}

#[test]
fn bind_defines_pl_beside_longer_names_and_skips_soul_arguments() {
    let d = project(
        "\\documentclass{article}\n\\def\\plotsize{0.96}\n\\begin{document}\n\\hl{We drive 63.2 km.} We reach 63.2.\n\\end{document}\n",
        "",
        r#"{"base": 63.2}"#,
    );
    paperlock(d.path(), &["bind", "main.tex", "r.json", "--apply"]);
    let tex = fs::read_to_string(d.path().join("main.tex")).unwrap();
    assert!(tex.contains("\\newcommand{\\pl}[2]{#2}"), "{tex}");
    assert!(tex.contains("\\hl{We drive 63.2 km.}"), "{tex}");
    assert!(tex.contains("reach \\pl{base}{63.2}."), "{tex}");
}

#[test]
fn bind_leaves_markup_years_and_ambiguous_numbers_alone() {
    let d = project(
        "\\documentclass{article}\n\\setlength{\\x}{1.5pt}\n\\begin{document}\nSection 2.5 and ResNet-101 in 2024, \\vspace{0.5em} $x^{2.5}$.\nWe train on 1{,}281{,}167 images and reach 71.5\\% and 0.25.\n\\begin{tabular}{p{2.5cm}c}\\cmidrule(lr){1-2} a & 63.2 \\\\ \\end{tabular}\n\\end{document}\n",
        "",
        r#"{"images": 1281167, "top1": 0.715, "a": 0.25, "b": 0.25, "base": 63.2,
            "s": 2.5, "r": 101, "y": 2024, "w": 1.5, "h": 0.5}"#,
    );
    let out = paperlock(d.path(), &["bind", "main.tex", "r.json", "--apply"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("Wrapped 3 number(s); left 1 ambiguous"),
        "{text}"
    );
    let tex = fs::read_to_string(d.path().join("main.tex")).unwrap();
    assert!(tex.contains("\\pl{images}{1{,}281{,}167}"), "{tex}");
    assert!(tex.contains("\\pl{top1}{71.5}\\%"), "{tex}");
    assert!(tex.contains("& \\pl{base}{63.2}"), "{tex}");
    let check = paperlock(d.path(), &["check", "main.tex"]);
    assert_eq!(
        check.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}

#[test]
fn bind_refuses_a_file_with_no_document_and_writes_nothing() {
    let body = "We reach 63.2.\n";
    let d = project(body, "", r#"{"base": 63.2}"#);
    let out = paperlock(d.path(), &["bind", "main.tex", "r.json", "--apply"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("has no \\begin{document}"), "{err}");
    assert_eq!(fs::read_to_string(d.path().join("main.tex")).unwrap(), body);
}

#[test]
fn bind_keys_use_the_whole_path_when_the_last_name_repeats() {
    let d = project(
        "\\documentclass{article}\n\\begin{document}\n82.3 and 83.1.\n\\end{document}\n",
        "",
        r#"{"vit_b": {"ln": 82.3}, "vit_l": {"ln": 83.1}}"#,
    );
    paperlock(d.path(), &["bind", "main.tex", "r.json", "--apply"]);
    let tex = fs::read_to_string(d.path().join("main.tex")).unwrap();
    assert!(
        tex.contains("\\pl{vit-b-ln}{82.3} and \\pl{vit-l-ln}{83.1}"),
        "{tex}"
    );
}

#[test]
fn bind_sees_pl_defined_in_a_style_the_paper_loads() {
    let main = "\\documentclass{article}\n\\usepackage{amsmath, macros}\n\\begin{document}\nWe reach 63.2.\n\\end{document}\n";
    let d = project(main, "", r#"{"base": 63.2}"#);
    fs::write(d.path().join("macros.sty"), "\\RequirePackage[x]{inner}\n").unwrap();
    fs::write(d.path().join("inner.sty"), "\\newcommand{\\pl}[2]{#2}\n").unwrap();
    let out = paperlock(d.path(), &["bind", "main.tex", "r.json", "--apply"]);
    assert_eq!(out.status.code(), Some(0));
    let tex = fs::read_to_string(d.path().join("main.tex")).unwrap();
    assert!(tex.contains("\\pl{base}{63.2}"), "{tex}");
    assert!(!tex.contains("\\newcommand"), "{tex}");
}

#[test]
fn bind_lists_a_repeated_ambiguous_value_once() {
    let body = format!(
        "\\documentclass{{article}}\n\\begin{{document}}\n{}0.25 and 0.25.\n\\end{{document}}\n",
        "0.25.\n".repeat(5)
    );
    let d = project(&body, "", r#"{"a": 0.25, "b": 0.25}"#);
    let out = paperlock(d.path(), &["bind", "main.tex", "r.json"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("is ambiguous").count(), 1, "{text}");
    assert!(
        text.contains(
            "main.tex:3  0.25 is ambiguous: a in r.json, b in r.json (7 times; also main.tex:4, main.tex:5, main.tex:6 and 2 more lines)"
        ),
        "{text}"
    );
    assert!(text.contains("left 7 ambiguous"), "{text}");
}
