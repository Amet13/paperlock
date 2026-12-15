# The paper pipeline

Four small tools that cover the life of a machine learning paper, from the first
experiment to the camera-ready PDF. Each one works alone. Together they make sure the
paper says what the experiments showed, builds cleanly, meets the venue's rules, survives
review and ships correctly.

```
experiment ──► draft ──► submit ──► reviews ──► rebuttal ──► camera-ready ──► arXiv
   paperlock      overfull              proofback                 shipout
```

| Stage | Tool | Question it answers |
|---|---|---|
| Results into the paper | [paperlock](https://github.com/Amet13/paperlock) | Does every number in the paper still match the latest run? |
| Before you submit | [overfull](https://github.com/Amet13/overfull) | Does it build, are the references real, does it meet the venue's rules? |
| After they read it | [proofback](https://github.com/Amet13/proofback) | Which source line does each reviewer comment point to, and what did you do about it? |
| Camera-ready and arXiv | [shipout](https://github.com/Amet13/shipout) | Is the final source anonymous (or not), flat, clean and packaged for the venue and arXiv? |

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
shipout check paper/main.tex          # before the camera-ready
shipout pack paper/main.tex -o out/   # flat, clean bundle for the venue and arXiv
```

## Status

overfull and proofback are released. paperlock and shipout are new: each has a first
working slice (see its README for what exists today). Shared pieces such as a common
finding format are agreed here first and then added to each tool; none is built yet.

Product strategy, roadmap and success metrics: [strategy](https://github.com/Amet13/paperlock/blob/main/docs/strategy.md).
