#!/usr/bin/env bash
# Prints the next release version from the Conventional Commits since the last v* tag:
# a breaking change bumps the major (the minor while still 0.x), feat the minor, anything else
# the patch. With no tag yet, the first release is the workspace version. Prints nothing when
# there are no new commits.
set -euo pipefail

last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
if [[ -z "$last" ]]; then
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml
  exit 0
fi

log=$(git log "$last..HEAD" --format='%s%n%b')
[[ -z "$(git rev-list "$last..HEAD")" ]] && exit 0

IFS=. read -r major minor patch <<<"${last#v}"
if grep -qE '^[a-z]+(\([^)]*\))?!:|^BREAKING CHANGE:' <<<"$log"; then
  if ((major == 0)); then minor=$((minor + 1)); patch=0; else major=$((major + 1)); minor=0; patch=0; fi
elif grep -qE '^feat(\([^)]*\))?:' <<<"$log"; then
  minor=$((minor + 1)); patch=0
else
  patch=$((patch + 1))
fi
echo "$major.$minor.$patch"
