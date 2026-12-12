#!/usr/bin/env bash
# The files an unattended merge must not change, shared by label-agent.sh (which decides
# whether to add the `automerge` label) and automerge.sh (which re-checks at merge time,
# because the label stays on a pull request after later pushes). Sourced, not run.
#
# PROTECTED_ALL: nobody but Dependabot may change these without a person merging.
# PROTECTED_AGENT: also protected for the owner's own (agent) pull requests.
PROTECTED_ALL='^(\.github/|deny\.toml$|action\.yml$|(packaging/)?install\.(sh|ps1)$|\.husky/)|(^|/)\.cargo/config(\.toml)?$|(^|/)rust-toolchain(\.toml)?$'
PROTECTED_AGENT='^(SECURITY\.md$|Dockerfile$)'

# No package manager workspace file here, so nothing to compare (kept so the callers match
# the other repositories).
pnpm_trust_changed() { return 1; }

# Dependabot's exemption from the protected-file checks holds only while every commit on the
# pull request is Dependabot's own, signed. Fails closed.
#   only_dependabot_commits <pull request number>
only_dependabot_commits() {
  local verdicts
  verdicts="$(gh api "repos/$GH_REPO/pulls/$1/commits?per_page=100" --paginate --jq \
    '.[] | if ((.author.login // "") | IN("dependabot[bot]", "app/dependabot")) and
      ((.committer.login // "") | IN("dependabot[bot]", "app/dependabot")) and
      (.commit.verification.verified == true) then "ok" else "bad" end')" || return 1
  [ -n "$verdicts" ] && ! grep -qv '^ok$' <<< "$verdicts"
}
