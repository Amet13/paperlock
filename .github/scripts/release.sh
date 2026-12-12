#!/usr/bin/env bash
# Release helpers, used by release.yml. Run from the repository root.
#   release.sh version           print the version in Cargo.toml
#   release.sh bump <level|x.y.z>  set the version in Cargo.toml and Cargo.lock, date the changelog
#   release.sh check <version>   fail unless Cargo.toml, Cargo.lock and CHANGELOG.md agree
#   release.sh notes <version>   write target/release-notes.md from the changelog section
set -euo pipefail

version() { sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1; }
name() { sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1; }

case "${1:-}" in
  version) version ;;
  bump)
    cur="$(version)"; arg="${2:?level or version}"
    IFS=. read -r ma mi pa <<< "${cur%%-*}"
    case "$arg" in
      patch) new="$ma.$mi.$((pa + 1))" ;;
      minor) new="$ma.$((mi + 1)).0" ;;
      major) new="$((ma + 1)).0.0" ;;
      [0-9]*.[0-9]*.[0-9]*) new="$arg" ;;
      *) echo "bad bump: $arg" >&2; exit 2 ;;
    esac
    sed -i.bak "0,/^version = \".*\"/s//version = \"$new\"/" Cargo.toml && rm -f Cargo.toml.bak
    cargo update --workspace --quiet
    today="$(date -u +%F)"
    awk -v v="$new" -v d="$today" '/^## Unreleased/ && !done { print; print ""; print "## " v " - " d; done=1; next } { print }' CHANGELOG.md > CHANGELOG.md.new
    mv CHANGELOG.md.new CHANGELOG.md
    echo "$new" ;;
  check)
    v="${2:?version}"
    [ "$(version)" = "$v" ] || { echo "Cargo.toml says $(version), not $v" >&2; exit 1; }
    grep -qE "^## $v( |$)" CHANGELOG.md || { echo "CHANGELOG.md has no section for $v" >&2; exit 1; }
    grep -A1 "^name = \"$(name)\"" Cargo.lock | grep -q "version = \"$v\"" || { echo "Cargo.lock is not at $v" >&2; exit 1; }
    echo "release $v is consistent" ;;
  notes)
    v="${2:?version}"; mkdir -p target
    awk -v v="$v" '$0 ~ "^## " v "( |$)" {on=1; next} /^## /{on=0} on' CHANGELOG.md | sed '/./,$!d' > target/release-notes.md
    [ -s target/release-notes.md ] || echo "Release $v" > target/release-notes.md ;;
  *) echo "usage: release.sh version|bump|check|notes" >&2; exit 2 ;;
esac
