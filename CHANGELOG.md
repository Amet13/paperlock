# Changelog

All notable changes to paperlock. Versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Changed

- `paperlock bind` lists each number it leaves alone once, with how often it appears and the first places, instead of one line per place (#93).

## 0.6.2 - 2027-01-01

### Fixed

- `paperlock bind` stops when the file it is given has no `\begin{document}`; before, it wrapped the numbers without defining `\pl`, and the paper no longer compiled.
- `paperlock bind` no longer defines `\pl` a second time when one of the paper's own `.sty` or `.cls` files already does; before, the paper stopped compiling with "Command \pl already defined".
- `paperlock bind` names a key after the whole path when two results end in the same name: `vit-b-ln`, not `ln`.

## 0.6.1 - 2026-12-28

### Fixed

- The build-from-source command in the README and on the site names the package (`cargo install --git ... paperlock`); without it cargo stopped with "multiple packages". The Action example pins the current version.
- The paper template's CI builds the PDF before `overfull` checks it; before, the job failed on every push because there was nothing to check. It also pins current releases of both Actions.

## 0.6.0 - 2026-12-22

### Added

- `paperlock bind main.tex results.json` finds the numbers in the paper that are in the results and wraps them in `\pl`, with their `[[bind]]` entries. It shows a diff; `--apply` writes it (#65).
- `paperlock diff <git-ref|old.lock>`: lists each bound number and figure that changed since a tag, commit or older lock (old, new), plus added and removed ones. `--json` prints the list; `--fail-on-change` exits 1 when anything changed. `paperlock lock` now also records every `\pl` number in `paperlock.lock`, so run it before you tag a submission. Part of #57.
- `stat = "mean_std"` on a `[[bind]]`: bind `mean ± std` over a results column (CSV or JSON) in one mark, and `fix` updates both numbers. Closes #53.
- New warning `single-seed`: a number bound to one run (`runs.N...`) while the export holds other runs with the same name or the same params apart from the seed. Closes #47.
- New warning `stale-best`: a bold `\pl` cell in a table that is no longer the best of its column after the results changed. Closes #52.

### Changed

- New website design: the home page shows your source, what the tool says about it and the fix, in white and dark green.

### Fixed

- `check` compares numbers by value: `1,234,567` (also with `\,` or `{,}`) is no longer stale against 1234567, nor `1e-5` against 0.00001 (#60).
- `check` no longer says "Every number matches the results" about numbers it did not read. It now follows `\input name`, `\subfile`, `\import` and `../` paths inside the project, and finds marks with a space or line break between `\pl`, the key and the value, and marks after `\verb` on the same line. An included file it cannot find is the new warning `unread-file`, and a paper with no marks says "Nothing was checked".
- `fix` replaces only the number: `\pl{acc}{\textbf{90.5}}` keeps its `\textbf`. A bold number or a Unicode minus sign is no longer stale by itself.
- Marks in a `comment` environment, in `\iffalse..\fi` or after `\end{document}` are not reported.
- Marks inside `verbatim`, `lstlisting`, `minted` and `\verb`, and `\pl{#1}{..}` in a macro definition, are no longer reported. Findings in `\input` files show `sec/a.tex`, not `./sec/a.tex`, on Windows too. A path that does not exist now says so, not "No paperlock.toml found".

## 0.4.0 - 2026-12-15

### Changed

- Docs and site: the pipeline is three tools (paperlock, overfull, proofback). The header strip, cards, footer, README and pipeline page no longer mention the shared hub repository or shipout.
- The LaTeX reader and finding severity now come from the shared `pipeline-core` crate.

### Added

- `check --sarif FILE` writes the findings as SARIF 2.1.0, and `check --fail-on warning|error|never` chooses which findings give exit code 1. The Action has matching `sarif` and `fail-on` inputs.
- Figure binding: list a `[[figure]]` (file, source, optional run id path) in `paperlock.toml`, run `paperlock lock` to record the figure and its results in `paperlock.lock`, and `check` reports `stale-figure` when the results change afterwards, `missing-figure` and `unlocked-figure`.
- `paperlock import FILE [--out FILE]` turns a Weights & Biases or MLflow export (.json or .csv) into one results file to bind to, without network access.
- `templates/paper`: a paper with `paperlock.toml` and a CI workflow for paperlock and overfull, ready to use as a template repository.
- A cargo-fuzz target (`fuzz/`) that feeds arbitrary input to the mark scanner, config, CSV and path parsers.

## 0.3.0 - 2026-12-15

### Changed

- Version line: paperlock, overfull, proofback and shipout now share one release cycle and version line, starting with 0.3.0 for all four. No change in behaviour or output.
- Site: one header, hero, footer and page width on all four tool sites (design system v4).
- Website deploys after CI finishes on `main`.
- Release: the release pull request is opened with a real token so its required check runs.

## 0.2.0 - 2026-12-14

### Added
- GitHub Action (`action.yml`) with the shared inputs `path`, `main` and `json`: `uses: Amet13/paperlock@main`. It builds paperlock from the action's source, prints findings and fails the step when a number is stale.
- `check --json` follows the shared finding format `paper-pipeline/finding/v1`: every finding now has `tool`, `severity`, `fix_hint` and `docs_url` next to `rule`, `file`, `line` and `message`. The schema is in `docs/schemas/finding-v1.schema.json`.
- Repository: `.gitattributes` pins LF line endings so Windows checkouts hash the shared site CSS the same.
- Site: one design system for all four tool sites (`site/pipeline.shared.css`, shared byte for byte): the same pipeline bar on top, header, sections, terminal, table and pipeline cards, one accent colour per tool, one shared theme choice across the four sites. Changing it needs all four repositories updated together; a check records its hash.

- First working slice: `paperlock check`, `paperlock fix` and `paperlock sty`. Bind numbers in the
  paper with `\pl{key}{value}`, point each key at a JSON or CSV result in `paperlock.toml`, and
  find every number that no longer matches. Rules: `stale-number`, `unknown-key`, `unverifiable`.
