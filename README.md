<div align="center">

# paperlock ▮

**Lock the numbers in your paper to the results that produced them.**

Part of the paper pipeline: paperlock → [overfull](https://github.com/Amet13/overfull) → [proofback](https://github.com/Amet13/proofback)

[Website](https://amet13.github.io/paperlock/) ·
[Pipeline](docs/pipeline.md) ·
[Changelog](CHANGELOG.md)

</div>

You rerun an experiment, the accuracy moves from 91.2 to 91.6, and the abstract still says
91.2. paperlock finds every number in your `.tex` that no longer matches your results files,
with the file and line, and can fix them for you.

No model decides anything: it compares the text in your paper with the value in your JSON or
CSV file. When it cannot read the result, it says "unverifiable" and why; it never says "fine".

## In one minute

1. Wrap each number that comes from an experiment. Put `paperlock sty` in your preamble.

   ```latex
   Our model reaches \pl{acc}{91.2}\% accuracy and an F1 of \pl{f1}{0.884}.
   ```

2. Say where each key comes from in `paperlock.toml`, next to your paper:

   ```toml
   [[bind]]
   key = "acc"
   source = "results/metrics.json"   # .json or .csv, relative to this file
   path = "test.accuracy"            # keys and array indexes, joined by dots
   format = "percent:1"              # 0.9123 -> 91.2
   ```

3. Check, then fix:

   ```console
   $ paperlock check main.tex
   sections/more.tex:1  stale-number  \pl{acc} says 90.5 but the results say 91.2. Run `paperlock fix`.
   $ paperlock fix main.tex
   Updated 1 number(s).
   ```

`check` follows `\input`, `\include`, `\subfile` and `\import` from the main file, or scans every `.tex` file when you
give it a folder. A complete example is in [`examples/paper`](examples/paper).

## Start from a paper you already have

`paperlock bind` finds the numbers in your tables and text that are in your results files,
and writes the marks and the `[[bind]]` entries for you:

```console
$ paperlock bind main.tex results/metrics.json            # shows the diff
$ paperlock bind main.tex results/metrics.json --apply    # writes it
```

It matches each number at the precision the paper shows, also times 100. A number that fits
several results is listed as ambiguous and left alone. Years, section and table numbers,
citations, `\ref`, lengths and the preamble are skipped. Read the diff: a result can equal a
number that means something else.

## Install

```bash
curl -fsSL https://github.com/Amet13/paperlock/releases/latest/download/install.sh | sh
```

On Windows: `irm https://github.com/Amet13/paperlock/releases/latest/download/install.ps1 | iex`.
Each release has SHA-256 checksums. To build from source instead:
`cargo install --git https://github.com/Amet13/paperlock paperlock`.

In CI, use the Action: `uses: Amet13/paperlock@v0.6.0` with `path` and `main` (see [`action.yml`](action.yml)).

## Reference

**Formats**: `raw` (as in the file), `int`, `fixed:N` (N decimals), `percent:N` (times 100, N
decimals; write `\%` in the paper yourself, `fix` keeps it). Spaces, `$`, `\%` and
font commands such as `\textbf` are ignored when comparing, and `fix` keeps them. Numbers are
compared by value, so `1,234,567` matches 1234567 and `1e-5` matches 0.00001.

**Seeds**: `stat = "mean_std"` makes `path` a column (`acc` in a CSV, `runs.acc` in JSON) and the
paper shows `mean ± std` (sample std) of its rows, both in `format`. `fix` updates both numbers;
`\pm` and `±` count as equal.

**CSV**: each data row is an object keyed by the header, so `path = "1.acc"` is the `acc`
column of the second data row.

| Rule | Meaning |
|---|---|
| `stale-number` | The number in the paper differs from the result. |
| `unknown-key` | `\pl{key}` has no `[[bind]]` in `paperlock.toml`. |
| `unverifiable` | The result could not be read (missing file, missing path, not a number). |
| `stale-figure` | The results a `[[figure]]` was drawn from changed after `paperlock lock` recorded it. |
| `missing-figure` | A `[[figure]]` file does not exist. |
| `unlocked-figure` | A `[[figure]]` has no record in `paperlock.lock`, or the figure changed since. |
| `single-seed` | A number is bound to `runs.N...` and the export holds other runs with the same name, or the same params apart from `seed`. It may be best-of-N: bind to a mean instead. Warning. |
| `unread-file` | An included file was not found inside the project (the folder of `paperlock.toml`), so its numbers were not checked. Warning. |
| `stale-best` | A bold cell in a `tabular` of `\pl` marks is no longer the best of its column (higher or lower is read from the numbers written in the paper). Warning. |

**Figures**: list each figure with the results file it was drawn from, then record it:

```toml
[[figure]]
file = "figures/accuracy.pdf"
source = "results/metrics.json"
run = "run_id"                  # optional: a path inside the source that holds the run id
```

`paperlock lock` writes SHA-256 hashes to `paperlock.lock` (commit it). `check` then reports a
figure whose results changed since, so a stale plot cannot ship. It also records every `\pl` number,
so after a rebuttal `paperlock diff v1-submission` (a git tag, or an older lock file) lists which
numbers moved, from what to what.

**Experiment exports**: `paperlock import runs.csv --out results/runs.json` reads a Weights & Biases
or MLflow export (.json or .csv) into `{"runs": [{"id", "name", "metrics", "params"}]}`. Bind
to it with a path such as `runs.0.metrics.accuracy`. Nothing is fetched from the network.

**SARIF and severity**: `check --sarif out.sarif` writes SARIF 2.1.0 for GitHub code scanning.
`--fail-on error` fails only on errors, `--fail-on never` never fails on findings (default
`warning`: any finding fails). The Action has the same `sarif` and `fail-on` inputs.

**Template**: [`templates/paper`](templates/paper) is a paper with paperlock and overfull in CI.

**JSON**: `--json` prints an array in the shared pipeline format
([`finding-v1`](docs/schemas/finding-v1.schema.json)): `tool`, `rule`, `severity`, `file`, `line`,
`message`, `fix_hint`, `docs_url`, plus paperlock's `key`, `found` and `expected`.

**Exit codes**: `0` nothing to report, `1` findings, `2` paperlock could not run. Add `--json`
to `check` for machine-readable findings.

Sources must sit inside the project folder (no absolute paths, no `..`), are limited to 64 MB,
and are never fetched from the network.

## The paper pipeline

Three tools take a paper from experiment to camera-ready: paperlock (numbers match results),
overfull (build and venue rules before you submit) and proofback (reviews). Each works alone;
they share one output contract. See [the pipeline](docs/pipeline.md).

## License

Code: [MIT](LICENSE). Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Security: [SECURITY.md](SECURITY.md).
