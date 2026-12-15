# Contributing

Thanks for helping. paperlock is maintained by one person and a set of agents, so small,
focused pull requests with tests get merged fastest. Please read the
[Code of Conduct](CODE_OF_CONDUCT.md); security reports go through
[SECURITY.md](SECURITY.md), never a public issue.

## Setup

You need Rust 1.92 or later (`rustup`).

```bash
git clone https://github.com/Amet13/paperlock && cd paperlock
cargo build
cargo test --workspace
```

No local Rust? Open the repository in a dev container (VS Code "Reopen in Container" or
GitHub Codespaces): `.devcontainer/` installs the toolchain and builds once.

Before you push, run what CI runs:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Where things live

See [AGENTS.md](AGENTS.md) for the layout and rules, and [docs/pipeline.md](docs/pipeline.md)
for how this tool fits the others. Repository settings and conventions shared by every tool
in the pipeline are in [docs/repo-standards.md](docs/repo-standards.md).

## The most useful contribution: a small project that fails

If paperlock gave a wrong answer, or missed something a person would catch, send the smallest
project that shows it (a few lines of `.tex` and the data file) and what you expected.

## Rules for changes

- Fixed rules decide every verdict. When the tool cannot tell, it says so; it never guesses.
- Treat input files as untrusted: keep reads bounded and inside the project root.
- No network access and no telemetry.
- Add or update a test for every behaviour change; never skip or loosen a test to get green.
- Add a line to `CHANGELOG.md` under `## Unreleased` for user-visible changes. Releases are
  automatic ([RELEASING.md](RELEASING.md)); never tag or publish by hand.
- Use plain English in user-facing text. Errors say what to do next.
