#!/usr/bin/env python3
"""Run the Rust and Blood builds of paperlock on the same projects and compare what they do.

usage: compare.py RUST_BINARY BLOOD_BINARY [-v] [CASE_SUBSTRING]

For each case, each command's exit code, stdout and stderr, and every file left in the project,
must be identical. Cases marked `loose` differ only in the wording of a library's parse error:
they compare exit codes and files.
"""
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = []


def case(name, files, *commands, loose=False):
    CASES.append((name, files, commands, loose))


TOML = "[[bind]]\nkey='acc'\nsource='r.json'\npath='acc'\nformat='percent:1'\n"
CHECK = "check main.tex"
JSON = "check --json main.tex"


def project(tex, toml=TOML, results='{"acc": 0.9123}', **more):
    files = {"main.tex": tex, "paperlock.toml": toml, "r.json": results}
    files.update(more)
    return files


case("matching", project("We get \\pl{acc}{91.2}\\%.\n"), CHECK, JSON)
case("stale", project("line one\nWe get \\pl{acc}{90.0}\\%.\n"), CHECK, JSON,
     "check --sarif out.sarif main.tex", "check --fail-on never main.tex", "check --fail-on=error main.tex")
case("fix", project("We get \\pl{acc}{90.0}\\% and \\pl{acc}{91.2}\\%.\n"), "fix main.tex", CHECK)
case("unverifiable", project("\\pl{acc}{91.2}\n", results='{"other": 1}'), CHECK, JSON)
case("unknown-key", project("\\pl{nope}{1}\n"), CHECK, JSON)
case("no-config", {"main.tex": "\\pl{acc}{1}\n"}, CHECK, "lock", "diff HEAD")
case("source-outside", project("\\pl{acc}{1}\n", "[[bind]]\nkey='acc'\nsource='../x.json'\npath='a'\n"), CHECK)
schema = TOML + "[[bind]]\nkey='gone'\nsource='missing.json'\npath='a'\n"
case("three-findings", project("\\pl{acc}{1}\n\\pl{nope}{2}\n\\pl{gone}{3}\n", schema, '{"acc": 0.5}'),
     JSON, "check --sarif s.sarif main.tex", "check --fail-on error main.tex", "check .", "check")
case("warning-only", project("\\pl{gone}{3}\n", schema), CHECK, "check --fail-on error main.tex")

FIG = TOML + "[[figure]]\nfile='fig.png'\nsource='r.json'\nrun='run'\n"
fig = project("\\pl{acc}{50.0}\\%\n", FIG, '{"acc": 0.5, "run": "r1"}', **{"fig.png": "png-bytes"})
case("figure", fig, CHECK, "lock", CHECK, ("write", "r.json", '{"acc": 0.5, "run": "r2"}'), JSON, CHECK,
     ("write", "r.json", '{"acc": 0.5, "run": "r1"}'), ("write", "fig.png", "other"), CHECK,
     ("remove", "fig.png"), CHECK, "lock")
case("figure-bad-run", {**fig, "r.json": '{"acc": 0.5}'}, CHECK, "lock", JSON)
case("figure-twice", project("x", TOML + "[[figure]]\nfile='f'\nsource='r.json'\n[[figure]]\nfile='./f'\nsource='r.json'\n"), CHECK)
case("two-figures", project("x", "[[figure]]\nfile='b.png'\nsource='r.json'\n[[figure]]\nfile='a b.png'\nsource='r.json'\nrun='acc'\n",
     **{"a b.png": "a", "b.png": "b"}), "lock", "check", "diff paperlock.lock")

ODD = ("\\pl{a}{1} \\pl{b.c}{\\textbf{2}} \\pl{q}{it's} \\pl{d}{say \"x\"} \\pl{e}{both ' and \" here} \\pl{f}{a\nb} "
       "\\pl{g}{\\x '''} \\pl{é}{1} \\pl{h}{} \\pl{h}{3} \\pl{h}{4} \\pl{i}{x\"\"\"y} \\pl{j}{\ttab} \\pl{k}{\\textbf{'z'}} \\pl{'}{\x01}\n")
case("lock-quoting", project(ODD), "lock", "diff paperlock.lock", "diff paperlock.lock --json")
case("lock-empty", project("no marks"), "lock", "diff paperlock.lock")
case("diff", project("Acc \\pl{acc}{90.5}.\n", results='{"acc": 0.905}'), "lock", ("copy", "paperlock.lock", "old.lock"),
     ("write", "main.tex", "Acc \\pl{acc}{91.2}. \\pl{f1}{80}.\n"), "lock", "diff old.lock",
     "diff old.lock --fail-on-change --json", "diff paperlock.lock --fail-on-change", ("write", "main.tex", ""), "lock",
     "diff old.lock", "diff nope")
case("diff-git", project("Acc \\pl{acc}{90.5}.\n"), "lock", ("git", "init -q"), ("git", "add ."),
     ("git", "commit -q -m v1"), ("git", "tag v1"), ("write", "main.tex", "Acc \\pl{acc}{91.2}.\n"), "lock",
     "diff v1", "diff v1 --json", "diff nope")
case("diff-no-lock", project("x", **{"old.lock": "[figure]\n"}), "diff old.lock")
case("bad-lock", project("x", **{"paperlock.lock": "[nope]\n"}), "check", "diff paperlock.lock", loose=True)

for i, tex in enumerate(["\\input{sec/a}", "\\input sec/a", "\\input{\"sec/a.tex\"}", "\\include{sec/a}", "\\subfile{sec/a}",
                         "\\import{sec/}{a}", "\\subimport*{sec}{a}", "\\input{./sec/a}", "\\input{sec/../sec/a}"]):
    case(f"include-{i}", project(tex, **{"sec/a.tex": "\\pl{acc}{10.0}\n\\input{a}"}), CHECK, JSON, "fix main.tex")
case("include-missing", project("\\pl{acc}{91.2}\n\\input{../outside}\n\\input{glyphtounicode}\n\\input{main.bbl}\n\\import{d//}{x}"), CHECK, JSON)
case("folder", {"paper/main.tex": "\\pl{acc}{1}", "paper/b/c.TEX": "\\pl{acc}{2}", "paper/.hidden/d.tex": "\\pl{acc}{3}",
                "paper/target/e.tex": "\\pl{acc}{3}", "paperlock.toml": TOML, "r.json": '{"acc": 0.5}'},
     "check", "check paper", "check paper/", "check paper/main.tex", "check .", "check missing.tex", "fix paper", "lock paper")
case("no-marks", project("We get 91.2\\%."), CHECK, "fix main.tex")
case("fix-formatting", project("\\pl{acc}{\\textbf{10.0}} \\verb|x| \\pl{acc}{$10.0$\\,\\%} \\pl{acc}{BERT\\%} \\pl{acc}{−5}"), "fix main.tex", CHECK)
case("masking", project("% \\pl{acc}{1}\n\\verb|\\pl{acc}{1}| \\verb§x§ \\iffalse \\pl{acc}{2} \\ifx y \\fi \\else \\pl{acc}{3} \\fi\n"
     "\\begin{verbatim}\n\\pl{acc}{4}\n\\end{verbatim}\n\\url{h/%20x} \\pl{acc}{5} \\\\% \\pl{acc}{6}\n50\\% \\pl {acc}\n {7} é \\pl{ acc }{0.{9}}\n"
     "\\newcommand{\\x}[1]{\\pl{#1}{8}} \\place{acc}{9} \\lstinline!\\pl{acc}{10}!\n\\end{document} \\pl{acc}{11}\n"), CHECK, "fix main.tex")
case("values", project("\\pl{a}{1,234,567} \\pl{b}{1e-5} \\pl{c}{90 \\pm 1} \\pl{d}{42} \\pl{e}{true} \\pl{f}{+91.2} \\pl{g}{.5} \\pl{h}{5.}\n",
     "".join(f"[[bind]]\nkey='{k}'\nsource='r.json'\npath='{p}'\n{f}" for k, p, f in [
         ("a", "n", ""), ("b", "tiny", ""), ("c", "col", "stat='mean_std'\nformat='int'\n"), ("d", "half", "format='int'\n"),
         ("e", "t", ""), ("f", "s", "format='fixed:1'\n"), ("g", "half", ""), ("h", "big", "")]),
     '{"n": 1234567, "tiny": 1e-5, "col": [89, "91"], "half": 0.5, "t": true, "s": " 91.2 ", "big": 1e30}'), CHECK, JSON, "fix main.tex")
case("format-rounding", project("\\pl{a}{0} \\pl{b}{0} \\pl{c}{0} \\pl{d}{0} \\pl{e}{0}\n",
     "".join(f"[[bind]]\nkey='{k}'\nsource='r.json'\npath='{k}'\nformat='{f}'\n" for k, f in
             [("a", "int"), ("b", "fixed:2"), ("c", "percent:1"), ("d", "fixed:12"), ("e", "raw")]),
     '{"a": 2.5, "b": 0.125, "c": 0.91235, "d": -0.0, "e": 1.50E2}'), CHECK, "fix main.tex")
case("lookup-errors", project("\\pl{a}{1} \\pl{b}{1} \\pl{c}{1} \\pl{d}{1} \\pl{e}{1} \\pl{f}{1} \\pl{g}{1}\n",
     "".join(f"[[bind]]\nkey='{k}'\nsource='{s}'\npath='{p}'\n{f}" for k, s, p, f in [
         ("a", "r.json", "x.y", ""), ("b", "r.json", "l.9", ""), ("c", "r.json", "l.z", ""), ("d", "r.json", "n.z", ""),
         ("e", "r.json", "l", "format='int'\n"), ("f", "r.txt", "n", ""), ("g", "r.json", "n", "stat='mean_std'\n")]),
     '{"x": {}, "l": [1], "n": 3}', **{"r.txt": "1"}), CHECK, JSON)
case("bad-results", project("\\pl{acc}{1}\n", results="{nope"), CHECK, loose=True)
case("csv", project("\\pl{s}{90.0 $\\pm$ 1.0}\\% \\pl{t}{1}\n",
     "[[bind]]\nkey='s'\nsource='r.csv'\npath='acc'\nformat='percent:1'\nstat='mean_std'\n[[bind]]\nkey='t'\nsource='r.csv'\npath='1.seed'\n",
     **{"r.csv": "seed,acc\n1,0.910\n\n2,0.915\n3,0.911\n"}), CHECK, "fix main.tex", CHECK)
for i, bad in enumerate(["[[bind]]\nkey='a b'\nsource='r'\npath='a'\n", "[[bind]]\nkey=''\nsource='r'\npath='a'\n", TOML + TOML,
                         "[[bind]]\nkey='a'\nsource='/r'\npath='a'\n", TOML + "stat='median'\n",
                         TOML.replace("percent:1", "percent:99"), TOML.replace("percent:1", "bogus")]):
    case(f"config-error-{i}", project("x", bad), CHECK)
for i, bad in enumerate(["nope", "[[bind]]\nkey='a'\n", "[[bind]]\nkey=1\nsource='r'\npath='a'\n", "other=1\n"]):
    case(f"config-parse-{i}", project("x", bad), CHECK, loose=True)

SEEDS = ('{"runs":[{"id":"a","name":"base","metrics":{"acc":0.91},"params":{"lr":0.1,"seed":1}},'
         '{"id":"b","name":"base","metrics":{"acc":0.88},"params":{"lr":0.1,"seed":2}},'
         '{"id":"c","name":"base","metrics":{"acc":0.89},"params":{"lr":0.1,"seed":3}}],"mean":{"acc":0.8933}}')
one = "[[bind]]\nkey='acc'\nsource='r.json'\npath='runs.0.metrics.acc'\nformat='percent:1'\n"
case("single-seed", project("We get \\pl{acc}{91.0}\\%.\n", one, SEEDS), JSON, CHECK)
case("aggregate", project("We get \\pl{acc}{89.3}\\%.\n", one.replace("runs.0.metrics.acc", "mean.acc"), SEEDS), CHECK)

table = "\\begin{tabular}{lc}\nA & \\textbf{\\pl{a}{91.2}} \\\\\nB & \\pl{b}{88.0} % x & y\n\\end{tabular}\n"
ab = "".join(f"[[bind]]\nkey='{k}'\nsource='r.json'\npath='{k}'\nformat='fixed:1'\n" for k in "ab")
case("stale-best", project(table, ab, '{"a": 91.2, "b": 88.0}'), CHECK, ("write", "r.json", '{"a": 91.2, "b": 92.0}'), JSON)
case("stale-best-lower", project(table.replace("91.2", "70.0").replace("tabular}{lc", "tabularx}{lc").replace("end{tabular", "end{tabularx"),
     ab, '{"a": 90.0, "b": 89.0}'), CHECK)

case("example", None, CHECK, JSON, "check --sarif s.sarif main.tex", "fix main.tex", "lock", "check .")
case("example-bind", "example-unmarked", "bind main.tex results/metrics.json results/baselines.csv results/seeds.csv",
     "bind main.tex results/metrics.json results/baselines.csv results/seeds.csv --apply", CHECK,
     "bind main.tex results/metrics.json results/baselines.csv results/seeds.csv --apply", "lock")
case("bind-longer-names", project("\\documentclass{article}\n\\def\\plotsize{0.96}\n\\begin{document}\n\\hl{We drive 63.2 km.} We reach 63.2.\n\\end{document}\n",
     "", '{"base": 63.2}'), "bind main.tex r.json --apply")
case("bind-markup", project(
    "\\documentclass{article}\n\\setlength{\\x}{1.5pt}\n\\begin{document}\nSection 2.5 and ResNet-101 in 2024, \\vspace{0.5em} $x^{2.5}$.\nWe train on 1{,}281{,}167 images and reach 71.5\\% and 0.25.\n\\begin{tabular}{p{2.5cm}c}\\cmidrule(lr){1-2} a & 63.2 \\\\ \\end{tabular}\n\\end{document}\n",
    "", '{"images": 1281167, "top1": 0.715, "a": 0.25, "b": 0.25, "base": 63.2,"s": 2.5, "r": 101, "y": 2024, "w": 1.5, "h": 0.5}'),
    "bind main.tex r.json --apply", CHECK)
case("bind-pairs", project("Acc 90.0 $\\pm$ 1.0 and 91 and -2.5 and −3.5, 1.5\\times10^{5}, Tab.~4.5 §12.5\\\\[2.5pt] 7.5cm é1.5 100 28\n", "",
     '{"runs":[{"name":"Ünï Bért","acc":89,"x":-2.5,"y":-3.5},{"name":"Ünï Bért","acc":91,"x":1,"y":2}],"n":100,"m":28.07,"k":[89,91],"a.b":1.5,"seed":12.5}'),
     "bind main.tex r.json", "bind main.tex r.json --apply", CHECK)
case("bind-unicode-key", {"main.tex": "\\begin{document}\n12.5 0.75\n\\end{document}", "paperlock.toml": "",
     "r.json": '{"ΔACC":{"ŁÓDŹ":12.5},"Ωm ΑΒ":0.75}'}, "bind main.tex r.json --apply", CHECK)
case("bind-errors", project("x", ""), "bind main.tex nope.json", "bind nope.tex r.json", "bind main.tex /etc/hostname")
case("bind-fresh", {"main.tex": "\\begin{document}\n0.5 and 12.25\n\\end{document}", "r.json": '{"a b":{"c":0.5},"d":[12.25]}'},
     "bind main.tex r.json --apply", CHECK)

case("import-mlflow-csv", {"runs.csv": "run_id,metrics.acc,params.lr,tags.mlflow.runName\nr1,0.91,0.001,base\nr2,,x,\n"},
     "import runs.csv", "import runs.csv --out results.json", "import runs.csv --out=again.json")
case("import-wandb-csv", {"runs.csv": "\ufeffName,ID,State,loss,optimizer,big\nx,a,finished,0.2,adam,1e30\n\ny,b,x,inf,\"a,b\"\"c\",+5\n"}, "import runs.csv")
case("import-mlflow-json", {"a.json": '{"runs":[{"info":{"run_id":"r2"},"data":{"metrics":[{"key":"acc","value":0.5},{"key":"b"}],"params":[{"key":"lr","value":"0.1"}]}},{"info":{"run_uuid":7}}]}',
     "b.json": '{"run":{}}'}, "import a.json", "import b.json")
case("import-wandb-json", {"a.json": '[{"id":"a","name":"x","summary":{"loss":0.2,"_r":1},"config":{"lr":0.1}},{"id":5},3]',
     "b.json": '{"acc": 0.8, "_runtime": 12, "_wandb": {}, "z": [], "o": {}, "s": "q\\u0001\\n\\"é", "acc": 0.9}',
     "n.json": '{"a":[1e30,1e16,1e15,1.5e-7,0.00001,-0,-0.0,100E0,18446744073709551615,18446744073709551616,-9223372036854775809,2.50,1.0,1e-5,1e-6,123456789012345678.0,0.1,-12.75]}'},
     "import a.json", "import b.json", "import n.json")
case("import-errors", {"a.csv": "a,b\n1,2\n", "e.csv": "", "x.txt": "", "noext": "", "s.csv": "run_id,metrics.a\nr1\n"},
     "import a.csv", "import e.csv", "import x.txt", "import noext", "import s.csv", "import missing.json")
case("import-bad-json", {"a.json": "{"}, "import a.json", loose=True)

case("cli", project("x"), "", "--help", "-h", "--version", "-V", "help", "help check", "help help", "sty",
     "check --help", "check -h", "lock --help", "diff --help", "diff -h", "import --help", "bind --help", "bind -h",
     "fix --help", "sty --help", "frob", "--frob", "lock x y", "check --bogus", "check --fail-on x", "check --fail-on",
     "check --json --json", "diff", "bind a", "bind", "import", "import a b", "sty x", "check --sarif", "lock nope",
     "check -- --json")


def snapshot(d):
    """Every file of the project, with its own folder written as <dir>."""
    out = {}
    for p in sorted(d.rglob("*")):
        if p.is_file() and ".git" not in p.parts:
            out[str(p.relative_to(d))] = p.read_bytes().replace(str(d).encode(), b"<dir>")
    return out


def prepare(d, files):
    example = ROOT / "examples" / "paper"
    if files is None or files == "example-unmarked":
        shutil.copytree(example, d, dirs_exist_ok=True)
        if files == "example-unmarked":
            (d / "paperlock.toml").unlink()
            for name in ["main.tex", "sections/more.tex"]:
                text = (d / name).read_text()
                while True:
                    at = text.find("\\pl{")
                    if at < 0 or text[:at].endswith("command{"):
                        break
                    value = at + text[at:].index("}{") + 2
                    end = value + text[value:].index("}")
                    text = text[:at] + text[value:end] + text[end + 1:]
                (d / name).write_text(text)
        return
    for name, text in files.items():
        (d / name).parent.mkdir(parents=True, exist_ok=True)
        (d / name).write_bytes(text.encode())


def run(binary, d, command):
    if isinstance(command, tuple):
        if command[0] == "write":
            (d / command[1]).write_text(command[2])
        elif command[0] == "remove":
            (d / command[1]).unlink()
        elif command[0] == "copy":
            shutil.copy(d / command[1], d / command[2])
        else:
            env = dict(os.environ, GIT_AUTHOR_DATE="2000-01-01T00:00:00Z", GIT_COMMITTER_DATE="2000-01-01T00:00:00Z")
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false",
                            "-c", "tag.gpgsign=false", *command[1].split()], cwd=d, check=True, env=env, capture_output=True)
        return None
    p = subprocess.run([binary, *command.split()], cwd=d, capture_output=True, timeout=60)
    here = str(d).encode()
    return (p.returncode, p.stdout.replace(here, b"<dir>"), p.stderr.replace(here, b"<dir>"))


def main():
    args = [a for a in sys.argv[1:] if a != "-v"]
    verbose = "-v" in sys.argv
    binaries = [str(Path(a).resolve()) for a in args[:2]]
    only = args[2] if len(args) > 2 else ""
    failed, commands_run = [], 0
    for name, files, commands, loose in CASES:
        if only not in name:
            continue
        with tempfile.TemporaryDirectory() as tmp:
            dirs = [Path(tmp).resolve() / side / "p" for side in ("rust", "blood")]
            for d in dirs:
                d.mkdir(parents=True)
                prepare(d, files)
            problems = []
            for command in commands:
                results = [run(b, d, command) for b, d in zip(binaries, dirs)]
                if results[0] is None:
                    continue
                commands_run += 1
                if loose:
                    results = [r[0] for r in results]
                if results[0] != results[1]:
                    problems.append((command, results))
                snaps = [snapshot(d) for d in dirs]
                if snaps[0] != snaps[1]:
                    changed = sorted(k for k in set(snaps[0]) | set(snaps[1]) if snaps[0].get(k) != snaps[1].get(k))
                    problems.append((command, [{k: s.get(k) for k in changed} for s in snaps]))
                    break
            if problems:
                failed.append(name)
                print(f"FAIL {name}")
                for command, (rust, blood) in problems[: None if verbose else 2]:
                    print(f"  $ paperlock {command}\n    rust:  {str(rust)[:600]}\n    blood: {str(blood)[:600]}")
    print(f"{len(failed)} of {len([c for c in CASES if only in c[0]])} cases differ ({commands_run} commands run).")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
