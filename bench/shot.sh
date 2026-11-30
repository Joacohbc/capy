#!/usr/bin/env bash
# Launches capy under Xvfb, waits for a bench mark and captures a PNG screenshot.
# Usage: bench/shot.sh <output.png> [mark] [VAR=value...]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${CAPY_BIN:-$ROOT/target/release/capy}"
OUT_PNG=$1
MARK=${2:-ready}
shift $(($# >= 2 ? 2 : 1))

pgrep -x Xvfb >/dev/null || { Xvfb :99 -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 & sleep 1; }

LOG=$(mktemp)
env DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 CAPY_BENCH=1 "$@" "$BIN" >"$LOG" 2>&1 &
APP=$!
for _ in $(seq 1 200); do grep -q "^mark $MARK$" "$LOG" && break; sleep 0.1; done
sleep "${SHOT_DELAY:-1.5}"
mkdir -p "$(dirname "$OUT_PNG")"
DISPLAY=:99 xwd -root -silent | xwdtopnm 2>/dev/null | pnmtopng >"$OUT_PNG"
kill "$APP" 2>/dev/null || true
wait "$APP" 2>/dev/null || true
grep -v '^mark ' "$LOG" | head -20 || true
rm -f "$LOG"
