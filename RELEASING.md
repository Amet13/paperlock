# Releasing paperlock

Releases are planned, gated and published by agents and workflows. No person approves one.
This page is the process; every repository in the paper pipeline (overfull, proofback, paperlock
and the paper-pipeline hub) uses the same one. Shared repository rules are in [docs/repo-standards.md](docs/repo-standards.md).

## Release types

| Type | Cadence | Goal of the release | Version rule |
| --- | --- | --- | --- |
| Patch | Mondays, when the last release is at least 7 days old and shipped files changed | Fixes, dependency updates and docs for shipped behaviour, no new feature | `## Unreleased` has no `### Added` section |
| Minor | Mondays, when the last release is at least 14 days old | The next slice of the roadmap: one sentence naming the new commands, flags or rules | `## Unreleased` has `### Added`; everything is additive |
| Hotfix | Any day, at once | Repair a regression, a wrong result or a security problem in the latest release | Patch bump; skips the wait, not the gates |
| Major | When its milestone has no open issue; at most one a quarter | A breaking change that cannot wait: a removed flag, an exit code or output change, with the migration path | Breaking entries; released as `N.0.0` after `N.0.0-rc.1` has been out for 7 days |

Before 1.0.0, a breaking change is a minor release and says so in the changelog.

`release-proposal.yml` starts patch and minor releases (`.github/scripts/release-level.sh`
picks the level from the changelog). The release-readiness agent starts a hotfix or a major
release with the Release workflow and the version it names.

## Entry checklist (before the release starts)

- [ ] `main` is green: CI (lint, test on Linux and Windows, msrv, deny) and CodeQL.
- [ ] `## Unreleased` covers every user-visible change since the last tag, grouped under `Added`, `Changed` and `Fixed`.
- [ ] README and docs match the behaviour; rule ids and exit codes are unchanged or called out.
- [ ] The level follows semver; the pipeline conventions in `docs/pipeline.md` still hold.
- [ ] No open issue labelled `release-blocker`; no open `claude/*` pull request marked as part of this release.
- [ ] No open `cargo deny` advisory.
- [ ] Hotfix: the cause is named in the issue and a test fails without the fix.
- [ ] Major only: deprecation announced in an earlier minor, migration guide in `docs/`, `N.0.0-rc.1` out for 7 days.

## Gates (all required, none skippable)

1. Pull request checks passed (Linux).
2. The full CI run on `main` passed on the release commit, Windows included.
3. CodeQL has no new alert on `main`.
4. `release.sh check`: `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md` agree on the version.
5. Every built binary runs (the build job executes each one it can before upload).
6. Linux binaries need no glibc newer than 2.17.

## What a release contains

Tag `vX.Y.Z` and a GitHub Release with archives for Linux (x86_64, aarch64), macOS (x86_64,
aarch64) and Windows (x86_64, aarch64), a `.sha256` file for each, signed build provenance
(GitHub attestations), `install.sh` and `install.ps1`. Releases are immutable: a published tag
and its files never change. Fix forward with a patch.

## Exit checklist (after publishing)

- [ ] The Release run finished green: tag, GitHub Release, archives, checksums, provenance, install scripts.
- [ ] Smoke test: `install.sh` from the release installs a binary whose `--version` is the new version.
- [ ] The release notes match the changelog section.
- [ ] The other tools in the pipeline that pin or call this one are updated if the output format changed.
- [ ] 24 hours later: no new "Automation failed" issue and no regression report. If there is one, cut a hotfix.

## Who runs what

- **Every Monday 04:11 UTC:** `release-proposal.yml` starts the Release workflow when the cadence and `main` allow it.
- **Release-readiness routine:** decides hotfix and major releases, and when the checklist is a GO and `main` is green, starts the release itself. If a release job fails, it fixes the cause and runs it again.
- **Watchdog:** opens "Automation failed: Release" and closes it on the next success.
- The Release workflow opens `claude/release-vX.Y.Z`; `automerge.sh` merges it when CI passes and starts the release run.

## Rules for agents

- Follow semver from the changelog.
- Fix a failed release job yourself. Re-run only the failed job, once, for a runner or network reason; a code failure needs a fix pull request.
- Never skip a gate or a checklist item. If a gate cannot pass, fix the cause or wait for the next Monday.
- Never delete or move a published tag.
- Keep the CI-cost rules: pull request checks on Linux only, no re-runs or dispatches to force a merge.

## Opening the release pull request

Run `bash .github/scripts/release-pr.sh <patch|minor|major|X.Y.Z>` from a clean checkout of the default branch with a real token (an agent's or a person's `gh` login). The weekly Release proposal only opens a `Release due` issue. The pull request must not be opened by a workflow: a push made with the built-in token starts no pull_request run, and a dispatched run does not satisfy the ruleset's required check, so such a pull request can never merge. automerge.sh merges this one when CI passes and then starts release.yml, which releases the merged version.

The script does not move the `Amet13/paperlock@v…` pins in `README.md` and `templates/paper/.github/workflows/paper.yml`: a test fails until you push them to the release branch.
