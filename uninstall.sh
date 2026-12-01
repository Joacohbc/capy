#!/bin/sh
# Removes a capy installed by install.sh:
#
#   sh ~/.local/share/capy/uninstall.sh [--stop] [--purge] [--dry-run]
#   curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/uninstall.sh | sh -s -- [options]
#
# Removes capy, capyd, the menu entry and the icons. Settings (~/.config/capy) and state
# (~/.local/state/capy: workspace, backups of unsaved buffers, note staging) stay unless --purge.
# A running capyd owns every terminal and agent, so it is only stopped with --stop.
#
# Environment: CAPY_BIN_DIR (default ~/.local/bin), the XDG_* base directories.
set -eu

BIN_DIR="${CAPY_BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/capy"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/capy"
if [ -n "${XDG_RUNTIME_DIR:-}" ]; then RUNTIME_DIR="$XDG_RUNTIME_DIR/capy"; else RUNTIME_DIR="/tmp/capy-$(id -u)"; fi

say() { printf 'capy: %s\n' "$*"; }
die() { printf 'capy: error: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

STOP=0 PURGE=0 DRY_RUN=0
for arg in "$@"; do
  case "$arg" in
    --stop) STOP=1 ;;
    --purge) PURGE=1 ;;
    --dry-run) DRY_RUN=1 ;;
    -h | --help) echo "usage: uninstall.sh [--stop] [--purge] [--dry-run]"; exit 0 ;;
    *) die "unknown option $arg (use --stop, --purge or --dry-run)" ;;
  esac
done

remove() {
  for path in "$@"; do
    [ -e "$path" ] || [ -L "$path" ] || continue
    if [ "$DRY_RUN" = 1 ]; then say "would remove $path"; continue; fi
    rm -rf -- "$path"
    say "removed $path"
  done
}

running() { pgrep -x capyd >/dev/null 2>&1 || pgrep -x capy >/dev/null 2>&1; }

stop_capy() {
  running || return 0
  [ "$STOP" = 1 ] || die "capy is running: uninstalling closes every terminal and agent. Close what you need and run again with --stop"
  if [ "$DRY_RUN" = 1 ]; then say "would stop capy and capyd"; return; fi
  pkill -x capy 2>/dev/null || true
  pkill -x capyd 2>/dev/null || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    running || { say "stopped capy and capyd"; return; }
    sleep 0.5
  done
  die "capy or capyd did not stop; nothing was removed"
}

# Refuses to delete a capyd that is not capy's (another program with the same name).
[ ! -x "$BIN_DIR/capyd" ] || "$BIN_DIR/capyd" --protocol-version >/dev/null 2>&1 \
  || die "$BIN_DIR/capyd does not look like capy's; nothing was removed"

stop_capy

remove "$BIN_DIR/capy" "$BIN_DIR/capyd" "$BIN_DIR/.capy.new" "$BIN_DIR/.capyd.new"
remove "$DATA_DIR/applications/capy.desktop"
remove "$DATA_DIR"/icons/hicolor/*/apps/capy.png "$DATA_DIR"/icons/hicolor/*/apps/capy.svg
remove "$DATA_DIR/capy"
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
  say "capy was uninstalled (--purge also removes settings and state)"
  exit 0
fi

backups=$(ls -A "$STATE_DIR/backups" 2>/dev/null | wc -l)
[ "$backups" -eq 0 ] || say "discarding $backups backup(s) of unsaved buffers"
remove "$CONFIG_DIR" "$STATE_DIR" "$RUNTIME_DIR" "${TMPDIR:-/tmp}"/capy-web-clean-*
if [ "$DRY_RUN" = 1 ]; then say "dry run: nothing was removed"; else say "capy was uninstalled with its settings and state"; fi
