# Changelog

All notable changes to paperlock. Versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- First working slice: `paperlock check`, `paperlock fix` and `paperlock sty`. Bind numbers in the
  paper with `\pl{key}{value}`, point each key at a JSON or CSV result in `paperlock.toml`, and
  find every number that no longer matches. Rules: `stale-number`, `unknown-key`, `unverifiable`.
