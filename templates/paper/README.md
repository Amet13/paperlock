# Paper template

A LaTeX paper with the paper pipeline wired in:

- `paperlock.toml` binds `\pl{key}{value}` numbers in `main.tex` to `results/metrics.json`.
- `.github/workflows/paper.yml` runs paperlock and overfull on every push and pull request.

Use it as a GitHub template repository or copy the folder into your paper. Replace
`results/metrics.json` with your own results (or run `paperlock import` on a Weights & Biases or
MLflow export), keep `\pl{...}` around each number from an experiment, and run
`paperlock check main.tex` before you submit.
