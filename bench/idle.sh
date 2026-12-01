#!/usr/bin/env bash
# Measures idle CPU and PSS of capy and its WebKit processes under Xvfb.
# Usage: bench/idle.sh [settle_seconds] [measure_seconds]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${CAPY_BIN:-$ROOT/target/release/capy}"
SETTLE=${1:-12}
MEASURE=${2:-20}

pgrep -x Xvfb >/dev/null || { Xvfb :99 -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 & sleep 1; }
export DISPLAY=:99

env LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 "$BIN" >/dev/null 2>&1 &
APP=$!
sleep "$SETTLE"
# Optional: CLICK="x y" clicks there before measuring (e.g. to move focus away).
[ -n "${CLICK:-}" ] && { xdotool mousemove $CLICK click 1; sleep 1; }

pids() { echo "$APP" $(pgrep -P "$APP") $(pgrep -x capyd); }
ticks() { awk '{print $14 + $15}' "/proc/$1/stat" 2>/dev/null || echo 0; }

declare -A before
for p in $(pids); do before[$p]=$(ticks "$p"); done
sleep "$MEASURE"
hz=$(getconf CLK_TCK)
total_cpu=0
total_pss=0
for p in $(pids); do
  after=$(ticks "$p")
  cpu=$(awk -v a="$after" -v b="${before[$p]:-$after}" -v hz="$hz" -v s="$MEASURE" 'BEGIN{printf "%.1f", (a-b)/hz/s*100}')
  pss=$(awk '/^Pss:/{print int($2/1024)}' "/proc/$p/smaps_rollup" 2>/dev/null || echo 0)
  printf "%-18s cpu %5s%%  pss %4sM\n" "$(cat /proc/$p/comm)" "$cpu" "$pss"
  total_cpu=$(awk -v a="$total_cpu" -v b="$cpu" 'BEGIN{print a+b}')
  total_pss=$((total_pss + pss))
done
echo "TOTAL cpu ${total_cpu}%  pss ${total_pss}M"
kill "$APP" 2>/dev/null || true
wait "$APP" 2>/dev/null || true
