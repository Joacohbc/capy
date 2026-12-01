#!/bin/sh
# Installs (or updates) capy from the GitHub releases:
#
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh
#
# While the repository is private, either have `gh` logged in or pass a token:
#
#   curl -fsSL -H "Authorization: Bearer $GITHUB_TOKEN" \
#     https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | GITHUB_TOKEN=$GITHUB_TOKEN sh
#
# Environment: CAPY_VERSION (e.g. v0.2.0; default latest), CAPY_BIN_DIR (default ~/.local/bin).
set -eu

REPO="Joacohbc/capy"
BIN_DIR="${CAPY_BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
VERSION="${CAPY_VERSION:-latest}"

say() { printf 'capy: %s\n' "$*"; }
die() { printf 'capy: error: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

[ "$(uname -s)" = Linux ] || die "only Linux is supported"
[ "$(uname -m)" = x86_64 ] || die "only x86_64 builds are published (this is $(uname -m))"
has tar || die "tar is required"
has sha256sum || die "sha256sum is required"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT INT TERM

# Downloads the release's .tar.gz and .sha256 into $TMP, with gh or the REST API.
download() {
  if [ -z "${GITHUB_TOKEN:-}" ] && has gh && gh auth status >/dev/null 2>&1; then
    tag=""; [ "$VERSION" = latest ] || tag="$VERSION"
    gh release download $tag --repo "$REPO" --pattern 'capy-*-linux-x86_64.tar.gz*' --dir "$TMP" \
      || die "gh could not download release ${tag:-latest}"
    return
  fi
  has curl || die "curl is required"
  auth=""; [ -n "${GITHUB_TOKEN:-}" ] && auth="Authorization: Bearer $GITHUB_TOKEN"
  api="https://api.github.com/repos/$REPO/releases/latest"
  [ "$VERSION" = latest ] || api="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
  curl -fsSL ${auth:+-H "$auth"} -H "Accept: application/vnd.github+json" "$api" -o "$TMP/release.json" \
    || die "cannot read release $VERSION (private repository? set GITHUB_TOKEN or log in with gh)"
  # Pairs each asset's API url with its name; the API url serves the file with the token too.
  tr ',' '\n' <"$TMP/release.json" | sed -n 's/.*"url": *"\(https:[^"]*\/assets\/[0-9]*\)".*/\1/p' >"$TMP/urls"
  tr ',' '\n' <"$TMP/release.json" | sed -n 's/.*"name": *"\(capy-[^"]*linux-x86_64[^"]*\)".*/\1/p' >"$TMP/names"
  [ -s "$TMP/names" ] || die "release $VERSION has no linux-x86_64 build"
  paste "$TMP/urls" "$TMP/names" | while IFS="$(printf '\t')" read -r url name; do
    curl -fsSL ${auth:+-H "$auth"} -H "Accept: application/octet-stream" "$url" -o "$TMP/$name" \
      || die "download of $name failed"
  done
}

say "downloading $VERSION…"
download
archive=$(ls "$TMP"/capy-*-linux-x86_64.tar.gz 2>/dev/null | head -n1)
[ -n "$archive" ] || die "archive not found in the release"
(cd "$TMP" && sha256sum -c "$(basename "$archive").sha256" >/dev/null) || die "checksum mismatch"
tar -xzf "$archive" -C "$TMP"
src="${archive%.tar.gz}"

# Replace by rename: a running capy or capyd keeps its old file and picks the new one on restart.
mkdir -p "$BIN_DIR"
for bin in capy capyd; do
  install -m 755 "$src/$bin" "$BIN_DIR/.$bin.new"
  mv -f "$BIN_DIR/.$bin.new" "$BIN_DIR/$bin"
done

if [ -f "$src/capy.png" ]; then
  mkdir -p "$DATA_DIR/icons/hicolor/128x128/apps" "$DATA_DIR/applications"
  cp "$src/capy.png" "$DATA_DIR/icons/hicolor/128x128/apps/capy.png"
  cat >"$DATA_DIR/applications/capy.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=capy
Comment=Terminal manager and editor
Exec=$BIN_DIR/capy
Icon=capy
Terminal=false
Categories=Development;System;TerminalEmulator;
DESKTOP
  has update-desktop-database && update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
fi

say "installed $(basename "$src") in $BIN_DIR"
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "add $BIN_DIR to your PATH" ;; esac
if ! ldconfig -p 2>/dev/null | grep -q libwebkit2gtk-4.1; then
  say "missing libwebkit2gtk-4.1: sudo apt install libwebkit2gtk-4.1-0"
fi
if pgrep -x capyd >/dev/null 2>&1; then
  say "capyd is running the previous version; it updates when it restarts (terminals close then)"
fi
