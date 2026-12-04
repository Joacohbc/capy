#!/usr/bin/env bash
# Launches capy under Xvfb, sends a sequence of xdotool actions and captures a screenshot.
# Usage: bench/drive.sh <output.png> <action>...
#   actions: key:<chord> | type:<text> | sleep:<s> | click:<x> <y> | rclick:<x> <y> | dclick:<x> <y> | move:<x> <y>
#            | drag:<x1> <y1> <x2> <y2> | down:<x> <y> | up | shot:<file.png> | focus:<window title> | restart
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${CAPY_BIN:-$ROOT/target/release/capy}"
OUT_PNG=$1
shift

pgrep -x Xvfb >/dev/null || { Xvfb :99 -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 & sleep 1; }
export DISPLAY=:99

LOG=$(mktemp)
start() {
  : >"$LOG"
  env LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 CAPY_BENCH=1 "$BIN" >"$LOG" 2>&1 &
  APP=$!
  for _ in $(seq 1 200); do grep -q "^mark terminal-ready$" "$LOG" && break; sleep 0.1; done
  sleep 0.8
  xdotool search --sync --pid "$APP" --class capy windowactivate --sync 2>/dev/null || true
}
stop() {
  kill "$APP" 2>/dev/null || true
  wait "$APP" 2>/dev/null || true
}

start
for action in "$@"; do
  case $action in
    key:*) xdotool key --clearmodifiers "${action#key:}"; sleep 0.35 ;;
    type:*) xdotool type --delay 15 -- "${action#type:}"; sleep 0.2 ;;
    sleep:*) sleep "${action#sleep:}" ;;
    click:*) xdotool mousemove ${action#click:} click 1; sleep 0.4 ;;
    rclick:*) xdotool mousemove ${action#rclick:} click 3; sleep 0.4 ;;
    dclick:*) xdotool mousemove ${action#dclick:} click --repeat 2 --delay 60 1; sleep 0.4 ;;
    move:*) xdotool mousemove ${action#move:}; sleep 0.4 ;;
    focus:*) xdotool search --sync --onlyvisible --name "${action#focus:}" windowfocus --sync 2>/dev/null || true; sleep 0.3 ;;
    drag:*) set -- ${action#drag:}; xdotool mousemove "$1" "$2" mousedown 1; sleep 0.2; xdotool mousemove "$(( ($1 + $3) / 2 ))" "$(( ($2 + $4) / 2 ))"; sleep 0.1; xdotool mousemove "$3" "$4"; sleep 0.2; xdotool mouseup 1; sleep 0.4 ;;
    down:*) set -- ${action#down:}; xdotool mousemove "$1" "$2" mousedown 1; sleep 0.2 ;;
    up) xdotool mouseup 1; sleep 0.4 ;;
    shot:*) sleep 0.3; xwd -root -silent | xwdtopnm 2>/dev/null | pnmtopng >"${action#shot:}" ;;
    restart) sleep 1; stop; sleep 0.5; start ;;
  esac
done
sleep "${SHOT_DELAY:-1}"
mkdir -p "$(dirname "$OUT_PNG")"
xwd -root -silent | xwdtopnm 2>/dev/null | pnmtopng >"$OUT_PNG"
stop
grep -v "^mark [^e]" "$LOG" | head -20 || true
rm -f "$LOG"
