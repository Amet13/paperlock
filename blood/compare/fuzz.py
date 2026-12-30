#!/usr/bin/env python3
"""Feed both builds random papers made of LaTeX fragments and compare what they do.

usage: fuzz.py RUST_BINARY BLOOD_BINARY [ROUNDS] [FIRST_SEED]
"""
import json
import random
import sys
import tempfile
from pathlib import Path

from compare import run, snapshot

FRAGMENTS = [
    "\\pl{a}{1}", "\\pl{a}{91.2}", "\\pl{b}{90.0 $\\pm$ 1.0}", "\\pl{c}{\\textbf{88.0}}", "\\pl{d}{1,234}", "\\pl", "{", "}", "[", "]",
    "%", "\\%", "\\\\", "\\", "\n", " ", "  ", "$", "&", "~", "é", "—", "±", "\\pm", "−", "-", ".", ",", "{,}", "\\,",
    "\\verb|", "|", "\\lstinline!", "!", "\\iffalse", "\\ifx", "\\else", "\\fi", "\\iff", "\\url{", "\\href{",
    "\\begin{verbatim}", "\\end{verbatim}", "\\begin{comment}", "\\end{comment}", "\\begin{document}", "\\end{document}",
    "\\begin{tabular}{lc}", "\\end{tabular}", "\\textbf{", "\\bfseries", "\\hline", "\\input{s}", "\\input ", "\\input{",
    "\\import{.}{s}", "s", "#1", "\\newcommand{\\pl}[2]{#2}", "\\def\\pl", "\\section", "Table~", "Sec. ", "\\cite{", "\\ref{",
    "\\cmidrule(lr){1-2}", "\\times", "10^", "1", "7", "91.2", "88", "2024", "0.5", "1234", "cm", "x", "_{", "^", "#",
    "\\begin{thebibliography}", "\\setlength", "\\multicolumn{2}{c}{3.5}", "word ", "ResNet-", "\\*",
]

RESULTS = {"a": 91.2, "b": [89, 91], "c": 0.88, "d": 1234, "e": 7, "f": 0.5,
           "runs": [{"name": "m", "acc": 91.2, "loss": 0.5}, {"name": "m", "acc": 88, "loss": 1}]}

TOML = "".join(f"[[bind]]\nkey='{k}'\nsource='r.json'\npath='{k}'\n{f}" for k, f in [
    ("a", "format='fixed:1'\n"), ("b", "format='fixed:1'\nstat='mean_std'\n"), ("c", "format='percent:1'\n"), ("d", "format='int'\n")])


def text(rng):
    return "".join(rng.choice(FRAGMENTS) for _ in range(rng.randint(1, 60)))


def main():
    binaries = [str(Path(a).resolve()) for a in sys.argv[1:3]]
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 300
    first = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    failed = []
    for seed in range(first, first + rounds):
        rng = random.Random(seed)
        files = {"main.tex": text(rng), "s.tex": text(rng), "r.json": json.dumps(RESULTS), "paperlock.toml": TOML}
        if rng.random() < 0.5:
            files["main.tex"] = "\\documentclass{a}\n\\begin{document}\n" + files["main.tex"]
        with tempfile.TemporaryDirectory() as tmp:
            dirs = [Path(tmp).resolve() / side / "p" for side in ("rust", "blood")]
            for d in dirs:
                d.mkdir(parents=True)
                for name, body in files.items():
                    (d / name).write_bytes(body.encode())
            for command in ["check --json main.tex", "lock", "bind main.tex r.json", "fix main.tex", "bind main.tex r.json --apply", "check ."]:
                results = [run(b, d, command) for b, d in zip(binaries, dirs)]
                snaps = [snapshot(d) for d in dirs]
                if results[0] != results[1] or snaps[0] != snaps[1]:
                    failed.append(seed)
                    if len(failed) <= 4:
                        print(f"seed {seed}: paperlock {command}\n  main: {files['main.tex']!r}\n  s:    {files['s.tex']!r}")
                        print(f"  rust:  {str(results[0])[:500]}\n  blood: {str(results[1])[:500]}")
                        for name in sorted(set(snaps[0]) | set(snaps[1])):
                            if snaps[0].get(name) != snaps[1].get(name):
                                print(f"  {name}\n  rust:  {snaps[0].get(name)}\n  blood: {snaps[1].get(name)}")
                    break
    print(f"{len(failed)} of {rounds} random papers differ. Seeds: {failed[:20]}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
