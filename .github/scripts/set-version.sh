#!/usr/bin/env bash
# Stamps a version into the workspace, the Tauri config and the frontend package (in the CI
# checkout only; the repository keeps its own version).
set -euo pipefail
v="$1"
sed -i '/^\[workspace.package\]/,/^\[/s/^version = ".*"/version = "'"$v"'"/' Cargo.toml
sed -i 's/^  "version": ".*",/  "version": "'"$v"'",/' app/src-tauri/tauri.conf.json app/package.json
