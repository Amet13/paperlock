# The paper pipeline

Three small tools that cover the life of a machine learning paper, from the first
experiment to the camera-ready PDF. Each one works alone. Together they make sure the
paper says what the experiments showed, builds cleanly, meets the venue's rules, survives
review and ships correctly. The [paper-pipeline](https://github.com/Amet13/paper-pipeline)
repository is the hub: the shared finding format, repository standards and common library
that the three tools build on.

```
experiment ──► draft ──► submit ──► reviews ──► rebuttal ──► camera-ready ──► arXiv
   paperlock      overfull              proofback                overfull pack
```

| Stage | Tool | Question it answers |
|---|---|---|
| Results into the paper | [paperlock](https://github.com/Amet13/paperlock) | Does every number in the paper still match the latest run? |
| Before you submit, and camera-ready | [overfull](https://github.com/Amet13/overfull) | Does it build, are the references real, does it meet the venue's rules, and is the final source flat, clean and packaged for the venue and arXiv? |
| After they read it | [proofback](https://github.com/Amet13/proofback) | Which source line does each reviewer comment point to, and what did you do about it? |

Packaging for camera-ready and arXiv lives today in the `shipout` command of the hub
repository. It moves into `overfull pack`
([paper-pipeline#71](https://github.com/Amet13/paper-pipeline/issues/71)); `shipout` is
not a fourth tool.

## Shared conventions

Every tool follows the same contract, so they can be chained in a script, in CI or by a
coding agent:

- **Input**: a project folder and its main `.tex` file. No accounts, no API keys, no telemetry.
- **Output**: one finding per line as `file:line  rule-id  message`, or the same as JSON
  with `--json`. Rule ids are stable and documented.
- **Exit codes**: `0` nothing to report, `1` findings, `2` the tool could not run
  (bad input, missing file). Fix the input; do not retry.
- **No guessing**: when a tool cannot tell, it says "unknown" and why. It never invents a verdict.
- **Fixed rules, no model**: a model may write your paper; it never decides a check.
- **Plain config files** in the project root (`overfull.yml`, `paperlock.toml`), safe to commit.
- **One GitHub Action each**, same inputs (`path`, `main`, `json`), same failure rule.

## One flow

```bash
paperlock check paper/main.tex        # numbers match results/*.json
overfull check paper/main.tex         # builds, references, venue rules
proofback import reviews.pdf          # after the reviews arrive
shipout check paper/main.tex          # before the camera-ready (moves to overfull pack)
shipout pack paper/main.tex -o out/   # flat, clean bundle for the venue and arXiv
```

## Status

The three tools and the hub are released on one version line (0.3.x). Shared pieces such
as the finding format and the repository standards are agreed in the hub first and then
copied into each tool (`shared/` and `scripts/sync-shared.sh`).

Product strategy, roadmap and success metrics: [strategy](https://github.com/Amet13/paperlock/blob/main/docs/strategy.md).
