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

> **Status:** first working slice. JSON and CSV results, `check`, `fix`. Weights & Biases
> exports, tables and figures come next (see [docs/pipeline.md](docs/pipeline.md)).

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

`check` follows `\input` and `\include` from the main file, or scans every `.tex` file when you
give it a folder. A complete example is in [`examples/paper`](examples/paper).

## Reference

**Formats**: `raw` (as in the file), `int`, `fixed:N` (N decimals), `percent:N` (times 100, N
decimals; write `\%` in the paper yourself, `fix` keeps it). Spaces, `$` and `\%` are ignored
when comparing.

**Seeds**: `stat = "mean_std"` makes `path` a column (`acc` in a CSV, `runs.acc` in JSON) and the
paper shows `mean ± std` (sample std) of its rows, both in `format`. `fix` writes `91.2 ± 0.3`;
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
| `stale-best` | A bold cell in a `tabular` of `\pl` marks is no longer the best of its column (higher or lower is read from the numbers written in the paper). Warning. |

**Figures**: list each figure with the results file it was drawn from, then record it:

```toml
[[figure]]
file = "figures/accuracy.pdf"
source = "results/metrics.json"
run = "run_id"                  # optional: a path inside the source that holds the run id
```

`paperlock lock` writes SHA-256 hashes to `paperlock.lock` (commit it). `check` then reports a
figure whose results changed since, so a stale plot cannot ship.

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

## Install

```bash
cargo install --git https://github.com/Amet13/paperlock
```

Release binaries and a GitHub Action will follow.

## The paper pipeline

paperlock is one of three tools that cover a paper from experiment to camera-ready: paperlock
checks that the numbers in the paper match your results, overfull checks the build and the
venue's rules before you submit (and packs the final source for the venue and arXiv with
`overfull pack`), proofback handles the reviews. Each works alone and they share one contract
(exit codes, `file:line  rule-id  message`, `--json`).
See [the pipeline](https://github.com/Amet13/paperlock/blob/main/docs/pipeline.md).

## License

Code: [MIT](LICENSE). Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Security: [SECURITY.md](SECURITY.md).
