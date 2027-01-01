#!/bin/sh
# Copies the user skills of the repository (skills/<name>/ with a SKILL.md) to <destination>/<name>/,
# without Python bytecode. The Package step of build.yml puts them in the desktop archive.
set -eu

dest="${1:?usage: package-skills.sh <destination>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"

mkdir -p "$dest"
for manifest in "$root"/skills/*/SKILL.md; do
  cp -r "$(dirname "$manifest")" "$dest/"
done
find "$dest" -name __pycache__ -prune -exec rm -rf {} +
find "$dest" -name '*.pyc' -exec rm -f {} +
