#!/bin/sh
# Removes a capy installed by install.sh:
#
#   sh ~/.local/share/capy/uninstall.sh [--stop] [--purge] [--dry-run]
#   sh ~/.local/share/capy/uninstall.sh --remote HOST [--stop] [--purge] [--dry-run]
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/uninstall.sh | sh -s -- [options]
#
# Removes capy, capyd, the menu entry, the icons, the skills with their links in ~/.agents/skills and
# ~/.claude/skills (nothing else there), and the cache of remote capyd binaries. Settings
# (~/.config/capy) and state (~/.local/state/capy: workspace, backups of unsaved buffers, note
# staging, saved terminals, the memory of the Spaces) stay unless --purge, which also removes sockets, SSH control
# connections and exported prompts. A running capyd owns every terminal and agent, so it is only
# stopped with --stop.
#
# --remote HOST runs this same script on an SSH host where capy installed ~/.local/bin/capyd, with
# the other options; nothing changes on this machine.
#
# Environment: CAPY_BIN_DIR (default ~/.local/bin), the XDG_* base directories.
set -eu

BIN_DIR="${CAPY_BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/capy"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/capy"
CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/capy"
PROMPTS_DIR="/tmp/capy-prompts"
if [ -n "${XDG_RUNTIME_DIR:-}" ]; then RUNTIME_DIR="$XDG_RUNTIME_DIR/capy"; else RUNTIME_DIR="/tmp/capy-$(id -u)"; fi

say() { printf 'capy: %s\n' "$*"; }
die() { printf 'capy: error: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

STOP=0 PURGE=0 DRY_RUN=0 REMOTE=""
while [ $# -gt 0 ]; do
  case "$1" in
    --stop) STOP=1 ;;
    --purge) PURGE=1 ;;
    --dry-run) DRY_RUN=1 ;;
    --remote) [ $# -ge 2 ] || die "--remote needs a host"; REMOTE="$2"; shift ;;
    -h | --help) echo "usage: uninstall.sh [--remote HOST] [--stop] [--purge] [--dry-run]"; exit 0 ;;
    *) die "unknown option $1 (use --remote HOST, --stop, --purge or --dry-run)" ;;
  esac
  shift
done

if [ -n "$REMOTE" ]; then
  case "$REMOTE" in -* | *[[:space:]]*) die "invalid host: $REMOTE" ;; esac
  [ -f "$0" ] || die "--remote needs the script as a file: sh ~/.local/share/capy/uninstall.sh --remote $REMOTE"
  has ssh || die "ssh is not installed"
  forward=""
  [ "$STOP" = 0 ] || forward="$forward --stop"
  [ "$PURGE" = 0 ] || forward="$forward --purge"
  [ "$DRY_RUN" = 0 ] || forward="$forward --dry-run"
  say "uninstalling on $REMOTE"
  # The remote shell reads this script from stdin; the options are fixed words, never user text.
  # shellcheck disable=SC2086
  exec ssh -- "$REMOTE" sh -s --$forward <"$0"
fi

# What cannot be removed does not stop the rest; `finish` ends with an error then.
LEFT=0
remove() {
  for path in "$@"; do
    [ -e "$path" ] || [ -L "$path" ] || continue
    if [ "$DRY_RUN" = 1 ]; then say "would remove $path"; continue; fi
    if rm -rf -- "$path"; then say "removed $path"; else LEFT=1; say "could not remove $path"; fi
  done
}

finish() {
  [ "$LEFT" = 0 ] || die "$1, but something could not be removed (see above)"
  say "$1"
  exit 0
}

running() { pgrep -x capyd >/dev/null 2>&1 || pgrep -x capy >/dev/null 2>&1 || pgrep -x capy-web >/dev/null 2>&1; }

stop_capy() {
  running || return 0
  [ "$STOP" = 1 ] || die "capy is running: uninstalling closes every terminal and agent. Close what you need and run again with --stop"
  if [ "$DRY_RUN" = 1 ]; then say "would stop capy and capyd"; return; fi
  pkill -x capy 2>/dev/null || true
  pkill -x capy-web 2>/dev/null || true
  pkill -x capyd 2>/dev/null || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    running || { say "stopped capy, capy-web and capyd"; return; }
    sleep 0.5
  done
  die "capy, capy-web or capyd did not stop; nothing was removed"
}

# Refuses to delete a capyd that is not capy's (another program with the same name).
[ ! -x "$BIN_DIR/capyd" ] || "$BIN_DIR/capyd" --protocol-version >/dev/null 2>&1 \
  || die "$BIN_DIR/capyd does not look like capy's; nothing was removed"

stop_capy

remove "$BIN_DIR/capy" "$BIN_DIR/capyd" "$BIN_DIR/capy-web" "$BIN_DIR/.capy.new" "$BIN_DIR/.capyd.new" "$BIN_DIR/.capy-web.new"
remove "$DATA_DIR/applications/capy.desktop"
remove "$DATA_DIR"/icons/hicolor/*/apps/capy.png "$DATA_DIR"/icons/hicolor/*/apps/capy.svg
# Only the links that say exactly where capy installs the skill of their name; same rule as install.sh.
for link in "$HOME/.agents/skills"/* "$HOME/.claude/skills"/*; do
  [ -L "$link" ] || continue
  [ "$(readlink "$link" && echo .)" = "$(printf '%s\n.' "$DATA_DIR/capy/skills/${link##*/}")" ] || continue
  remove "$link"
done
remove "$DATA_DIR/capy"
remove "$CACHE_DIR"
if [ "$DRY_RUN" = 0 ]; then
  has update-desktop-database && update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
  has gtk-update-icon-cache && gtk-update-icon-cache -f -t -q "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
fi

if [ "$DRY_RUN" = 1 ] && [ "$PURGE" = 0 ]; then
  say "dry run: nothing was removed (--purge would also remove $CONFIG_DIR and $STATE_DIR)"
  exit 0
fi

if [ "$PURGE" = 0 ]; then
  [ -d "$CONFIG_DIR" ] && say "kept settings in $CONFIG_DIR"
  [ -d "$STATE_DIR" ] && say "kept state in $STATE_DIR"
  finish "capy was uninstalled (--purge also removes settings and state)"
fi

backups=$(ls -A "$STATE_DIR/backups" 2>/dev/null | wc -l)
[ "$backups" -eq 0 ] || say "discarding $backups backup(s) of unsaved buffers"
# Background OpenSSH masters of SSH spaces outlive capy for a while: close them first.
for ctl in "$RUNTIME_DIR"/ssh/ctl-*; do
  [ -S "$ctl" ] || continue
  if [ "$DRY_RUN" = 1 ]; then say "would close SSH connection $ctl"; continue; fi
  ssh -o ControlPath="$ctl" -O exit capy >/dev/null 2>&1 || true
done
remove "$CONFIG_DIR" "$STATE_DIR" "$RUNTIME_DIR" "${TMPDIR:-/tmp}"/capy-web-clean-*
# Shared by every user of the machine: only when it is ours.
[ ! -O "$PROMPTS_DIR" ] || remove "$PROMPTS_DIR"
if [ "$DRY_RUN" = 1 ]; then say "dry run: nothing was removed"; else finish "capy was uninstalled with its settings and state"; fi
