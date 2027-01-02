#!/bin/sh
# Installs (or updates) capy from the GitHub releases:
#
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --check
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --web
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --skills
#
# --skills also links capy's skills for AI agents (<data>/capy/skills, replaced by every install
# and update) in ~/.agents/skills and ~/.claude/skills. Whatever is there and is not capy's stays.
# Without it those folders do not change, except for capy's own link to a skill with a new name.
# --web installs only capy-web (with capyd and its UI bundle) from the static release tarball, for
# x86_64 or aarch64 and without any desktop library: a server, a Raspberry Pi or a container.
# --check only reports dependencies and the links of the skills. A missing system library stops the
# install before anything is replaced (CAPY_SKIP_DEPS=1 installs anyway); recommended and optional
# programs only warn.
# The script never runs sudo: it prints the command that installs what is missing.
# A private fork can authenticate with a logged-in `gh` or GITHUB_TOKEN.
#
# Environment: CAPY_VERSION (e.g. v0.2.0; default latest), CAPY_BIN_DIR (default ~/.local/bin),
# CAPY_SKIP_DEPS=1. Remove capy with uninstall.sh (copied to ~/.local/share/capy/).
set -eu

REPO="Joacohbc/capy"
BIN_DIR="${CAPY_BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
VERSION="${CAPY_VERSION:-latest}"

# Libraries capy cannot start without; the WebKitGTK package pulls in all of them.
CORE_LIBS="libwebkit2gtk-4.1.so.0 libjavascriptcoregtk-4.1.so.0 libgtk-3.so.0 libsoup-3.0.so.0"

# program|package|what stops working without it
RECOMMENDED="git|git|git client and note history
curl|curl|automatic updates
xdg-open|xdg-utils|opening links and files
fc-list|fontconfig|font list in Settings"

# program|what uses it. Every exec:<program> permission of a built-in plugin is listed here
# (app/src/plugins/plugins.test.js checks it).
OPTIONAL="docker|Docker plugin
df|disk meter of the System plugin
node|AI Usage plugin
gh|checking out pull requests
code|Open in VS Code"

say() { printf 'capy: %s\n' "$*"; }
die() { printf 'capy: error: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

CHECK_ONLY=0
WEB=0
LINK_SKILLS=0
[ $# -le 1 ] || die "use only one of --check, --web or --skills"
case "${1:-}" in
  --check) CHECK_ONLY=1 ;;
  --web) WEB=1 ;;
  --skills) LINK_SKILLS=1 ;;
  "") ;;
  *) die "unknown option $1 (use --check, --web or --skills)" ;;
esac

SKILLS_DIR="$DATA_DIR/capy/skills"
case "$LINK_SKILLS$SKILLS_DIR" in
  0* | 1/*) ;;
  *) die "--skills needs an absolute XDG_DATA_HOME" ;;
esac

# A link is capy's only when it says exactly where the skill of its name is installed. The same
# rule is in uninstall.sh. The mark keeps the line breaks that $(…) would drop.
is_skill_link() { [ -L "$1" ] && [ "$(readlink "$1" && echo .)" = "$(printf '%s\n.' "$SKILLS_DIR/${1##*/}")" ]; }
exists() { [ -e "$1" ] || [ -L "$1" ]; }

check_skills() {
  found=0
  for agent in "$HOME/.agents/skills" "$HOME/.claude/skills"; do
    for skill in "$SKILLS_DIR"/*/; do
      [ -d "$skill" ] || continue
      found=1
      name=$(basename "$skill")
      if is_skill_link "$agent/$name"; then state=linked
      elif exists "$agent/$name"; then state="not capy's"
      else state="not linked"; fi
      say "skill $name in $agent: $state"
    done
    for link in "$agent"/*; do
      is_skill_link "$link" && [ ! -d "$link" ] || continue
      found=1
      say "skill ${link##*/} in $agent: broken link"
    done
  done
  [ "$found" = 1 ] || say "no skills installed"
}

# A skill that changed its name: where capy's link to the old one was, now goes the new one. It asks
# for no option, because the user had already linked it.
rename_skill() {
  [ -d "$SKILLS_DIR/$2" ] && [ ! -d "$SKILLS_DIR/$1" ] || return 0
  for agent in "$HOME/.agents/skills" "$HOME/.claude/skills"; do
    is_skill_link "$agent/$1" || continue
    if ! exists "$agent/$2"; then
      ln -s "$SKILLS_DIR/$2" "$agent/$2" 2>/dev/null || { say "could not link $agent/$2"; continue; }
      say "the skill $1 is now $2, in $agent"
    fi
    rm -f -- "$agent/$1" || say "could not remove $agent/$1"
  done
}

# One folder that cannot be written does not stop the other, nor the install.
link_skills() {
  for agent in "$HOME/.agents/skills" "$HOME/.claude/skills"; do
    if ! mkdir -p "$agent" 2>/dev/null || [ ! -w "$agent" ]; then
      say "cannot write $agent: no skills were linked there"
      continue
    fi
    for link in "$agent"/*; do
      if is_skill_link "$link" && [ ! -d "$link" ]; then rm -f -- "$link" || say "could not remove $link"; fi
    done
    for skill in "$SKILLS_DIR"/*/; do
      [ -d "$skill" ] || continue
      path="$agent/$(basename "$skill")"
      if is_skill_link "$path"; then continue; fi
      if exists "$path"; then say "kept $path: it is not capy's"; continue; fi
      ln -s "$SKILLS_DIR/${path##*/}" "$path" || say "could not link $path"
    done
  done
  say "the skills of capy are in $SKILLS_DIR; see their links with --check"
}

# True when an agent folder has nothing with the name of an installed skill.
skills_unlinked() {
  for agent in "$HOME/.agents/skills" "$HOME/.claude/skills"; do
    for skill in "$SKILLS_DIR"/*/; do
      [ -d "$skill" ] || continue
      exists "$agent/$(basename "$skill")" || return 0
    done
  done
  return 1
}

# apt, dnf, pacman or empty, from /etc/os-release.
package_manager() {
  ids=$( (. /etc/os-release 2>/dev/null && echo "${ID:-} ${ID_LIKE:-}") || true)
  case " $ids " in
    *" debian "* | *" ubuntu "*) echo apt ;;
    *" fedora "* | *" rhel "*) echo dnf ;;
    *" arch "*) echo pacman ;;
  esac
}

install_hint() {
  case "$(package_manager)" in
    apt) echo "sudo apt install $*" ;;
    dnf) echo "sudo dnf install $*" ;;
    pacman) echo "sudo pacman -S $*" ;;
    *) echo "install with your package manager: $*" ;;
  esac
}

webkit_package() {
  case "$(package_manager)" in
    apt) echo libwebkit2gtk-4.1-0 ;;
    dnf) echo webkit2gtk4.1 ;;
    pacman) echo webkit2gtk-4.1 ;;
    *) echo "WebKitGTK 4.1" ;;
  esac
}

ld_cache() {
  for ldconfig in ldconfig /sbin/ldconfig /usr/sbin/ldconfig; do
    "$ldconfig" -p 2>/dev/null && return
  done
}

# Prints the libraries a binary cannot load (ldd); without a binary or ldd, checks CORE_LIBS.
missing_libs() {
  if [ -n "${1:-}" ] && has ldd; then
    ldd "$1" 2>/dev/null | awk '/not found/ { print $1 }'
    return
  fi
  cache=$(ld_cache)
  [ -n "$cache" ] || return 0
  for lib in $CORE_LIBS; do
    printf '%s\n' "$cache" | grep -q "$lib" || echo "$lib"
  done
}

report_libs() {
  say "missing system libraries: $(echo $1)"
  say "  $(install_hint "$(webkit_package)")"
}

# Prints "program (purpose)" for each missing program of a list; with packages, a hint too.
missing_programs() {
  printf '%s\n' "$1" | while IFS='|' read -r program second third; do
    has "$program" && continue
    if [ -n "$third" ]; then echo "$program|$second|$third"; else echo "$program||$second"; fi
  done
}

report_programs() {
  label=$1 missing=$2
  [ -n "$missing" ] || return 0
  say "$label:"
  printf '%s\n' "$missing" | while IFS='|' read -r program package purpose; do
    say "  $program — $purpose"
  done
  packages=$(printf '%s\n' "$missing" | cut -d'|' -f2 | grep -v '^$' | tr '\n' ' ')
  [ -z "$packages" ] || say "  $(install_hint $packages)"
}

report_optional() {
  report_programs "recommended programs not found" "$(missing_programs "$RECOMMENDED")"
  report_programs "optional programs not found" "$(missing_programs "$OPTIONAL")"
}

download_tools_missing() {
  for tool in tar sha256sum; do has "$tool" || echo "$tool"; done
  has curl || has gh || echo "curl"
}

[ "$(uname -s)" = Linux ] || die "only Linux is supported"
# The desktop app ships for x86_64; capy-web (static) for x86_64 and aarch64.
ARCH=$(uname -m)
PREFIX=capy
if [ "$WEB" = 1 ]; then
  PREFIX=capy-web
  case "$ARCH" in
    x86_64 | aarch64) ;;
    arm64) ARCH=aarch64 ;;
    *) die "capy-web is published for x86_64 and aarch64 (this is $ARCH)" ;;
  esac
else
  [ "$ARCH" = x86_64 ] || die "only x86_64 builds are published (this is $ARCH); for capy-web use --web"
fi

if [ "$CHECK_ONLY" = 1 ]; then
  tools=$(download_tools_missing)
  installed=""; [ -x "$BIN_DIR/capy" ] && installed="$BIN_DIR/capy"
  libs=$(missing_libs "$installed")
  [ -z "$tools" ] || say "missing programs to install: $(echo $tools)"
  [ -z "$libs" ] || report_libs "$libs"
  report_optional
  check_skills
  [ -z "$tools$libs" ] || exit 1
  say "all required dependencies are present"
  exit 0
fi

tools=$(download_tools_missing)
[ -z "$tools" ] || die "missing programs to install: $(echo $tools) — $(install_hint $tools)"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT INT TERM

# Downloads the release's .tar.gz and .sha256 into $TMP, with gh or the REST API.
download() {
  if [ -z "${GITHUB_TOKEN:-}" ] && has gh && gh auth status >/dev/null 2>&1; then
    tag=""; [ "$VERSION" = latest ] || tag="$VERSION"
    # capy-<version> or capy-web-<version>: the version digit keeps one from matching the other.
    gh release download $tag --repo "$REPO" --pattern "$PREFIX-[0-9]*-linux-$ARCH.tar.gz*" --dir "$TMP" \
      || die "gh could not download release ${tag:-latest}"
    return
  fi
  has curl || die "curl is required"
  auth=""; [ -n "${GITHUB_TOKEN:-}" ] && auth="Authorization: Bearer $GITHUB_TOKEN"
  api="https://api.github.com/repos/$REPO/releases/latest"
  [ "$VERSION" = latest ] || api="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
  curl -fsSL ${auth:+-H "$auth"} -H "Accept: application/vnd.github+json" "$api" -o "$TMP/release.json" \
    || die "cannot read release $VERSION (no such release, or a private fork without GITHUB_TOKEN)"
  # Pairs each asset's API url with the name that follows it in the same asset (the API url
  # serves the file with the token too), then keeps the wanted archive and its checksum only.
  tr ',' '\n' <"$TMP/release.json" \
    | sed -n -e 's/.*"url": *"\(https:[^"]*\/assets\/[0-9]*\)".*/U \1/p' -e 's/.*"name": *"\([^"]*\)".*/N \1/p' \
    | awk '$1 == "U" { u = $2 } $1 == "N" && u != "" { print u "\t" $2; u = "" }' \
    | grep -E "$(printf '\t')$PREFIX-[0-9][^$(printf '\t')]*-linux-$ARCH\.tar\.gz(\.sha256)?\$" >"$TMP/assets" || true
  [ -s "$TMP/assets" ] || die "release $VERSION has no $PREFIX linux-$ARCH build"
  while IFS="$(printf '\t')" read -r url name; do
    curl -fsSL ${auth:+-H "$auth"} -H "Accept: application/octet-stream" "$url" -o "$TMP/$name" \
      || die "download of $name failed"
  done <"$TMP/assets"
}

say "downloading $VERSION…"
download
archive=$(ls "$TMP"/$PREFIX-[0-9]*-linux-$ARCH.tar.gz 2>/dev/null | head -n1)
[ -n "$archive" ] || die "archive not found in the release"
(cd "$TMP" && sha256sum -c "$(basename "$archive").sha256" >/dev/null) || die "checksum mismatch"
tar -xzf "$archive" -C "$TMP"
src="${archive%.tar.gz}"

# Replaces a folder of <data>/capy whole: `dist`, the UI bundle capy-web serves (it looks for it in
# <bin>/../share/capy/dist and in here), or `skills`. Older releases lack some. The old one is moved
# aside first: a file in it that cannot be deleted does not leave the install half done.
install_folder() {
  [ -d "$src/$1" ] || return 0
  mkdir -p "$DATA_DIR/capy"
  rm -rf "$DATA_DIR/capy/.$1.new"
  cp -r "$src/$1" "$DATA_DIR/capy/.$1.new"
  if exists "$DATA_DIR/capy/$1"; then mv "$DATA_DIR/capy/$1" "$DATA_DIR/capy/.$1.old.$$"; fi
  mv "$DATA_DIR/capy/.$1.new" "$DATA_DIR/capy/$1"
  rm -rf "$DATA_DIR/capy/.$1.old."* 2>/dev/null || say "some old files of $DATA_DIR/capy/.$1.old.* could not be deleted"
}

if [ "$WEB" = 1 ]; then
  mkdir -p "$BIN_DIR"
  for bin in capy-web capyd; do
    install -m 755 "$src/$bin" "$BIN_DIR/.$bin.new"
    mv -f "$BIN_DIR/.$bin.new" "$BIN_DIR/$bin"
  done
  install_folder dist
  say "installed $(basename "$src") in $BIN_DIR; start it with: capy-web (capy-web --help)"
  case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "add $BIN_DIR to your PATH" ;; esac
  exit 0
fi

# Checked on the downloaded binary before touching the installed one.
libs=$(missing_libs "$src/capy")
if [ -n "$libs" ]; then
  report_libs "$libs"
  [ "${CAPY_SKIP_DEPS:-}" = 1 ] || die "capy cannot start without them; nothing was installed (CAPY_SKIP_DEPS=1 installs anyway)"
  say "CAPY_SKIP_DEPS=1: installing anyway"
fi

# Replace by rename: a running capy or capyd keeps its old file and picks the new one on restart.
mkdir -p "$BIN_DIR"
for bin in capy capyd capy-web; do
  # Releases before capy-web was packaged lack it.
  [ -f "$src/$bin" ] || continue
  install -m 755 "$src/$bin" "$BIN_DIR/.$bin.new"
  mv -f "$BIN_DIR/.$bin.new" "$BIN_DIR/$bin"
done

# Icon in every size the archive has (plus the SVG) so menus, the panel and alt-tab all find it.
icons="$DATA_DIR/icons/hicolor"
if [ -d "$src/icons" ]; then
  for png in "$src"/icons/*x*.png; do
    size=$(basename "$png" .png)
    mkdir -p "$icons/$size/apps" && cp "$png" "$icons/$size/apps/capy.png"
  done
  [ -f "$src/icons/capy.svg" ] && mkdir -p "$icons/scalable/apps" && cp "$src/icons/capy.svg" "$icons/scalable/apps/capy.svg"
elif [ -f "$src/capy.png" ]; then
  mkdir -p "$icons/128x128/apps" && cp "$src/capy.png" "$icons/128x128/apps/capy.png"
fi
touch "$icons" 2>/dev/null || true
has gtk-update-icon-cache && gtk-update-icon-cache -f -t -q "$icons" >/dev/null 2>&1 || true

mkdir -p "$DATA_DIR/applications"
cat >"$DATA_DIR/applications/capy.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=capy
Comment=Terminal manager and editor
Exec=$BIN_DIR/capy
Icon=capy
Terminal=false
StartupWMClass=Capy
Categories=Development;System;TerminalEmulator;
DESKTOP
has update-desktop-database && update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true

install_folder dist
install_folder skills
rename_skill capy-delegate capy-move-to-machine

# Releases before uninstall.sh was packaged simply lack it. One from before the skills would leave
# their links broken, so it does not replace the installed one while there are skills.
if [ -f "$src/uninstall.sh" ] && { [ -d "$src/skills" ] || [ ! -d "$SKILLS_DIR" ]; }; then
  mkdir -p "$DATA_DIR/capy"
  install -m 755 "$src/uninstall.sh" "$DATA_DIR/capy/uninstall.sh"
fi

say "installed $(basename "$src") in $BIN_DIR"
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "add $BIN_DIR to your PATH" ;; esac
report_optional
if [ "$LINK_SKILLS" = 1 ]; then
  if [ -d "$src/skills" ]; then link_skills; else say "this version has no skills to link"; fi
elif skills_unlinked; then
  say "capy has skills for AI agents; run the installer with --skills to link them"
fi
if pgrep -x capyd >/dev/null 2>&1; then
  say "capyd is running the previous version; it updates when it restarts (terminals close then)"
fi
