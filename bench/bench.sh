#!/usr/bin/env bash
# Performance gate for capy. Runs inside the devcontainer under Xvfb (software rendering).
# Usage: bench/bench.sh [scenario...]   (default: all available scenarios)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${CAPY_BIN:-$ROOT/target/release/capy}"
OUT="$ROOT/bench/results"
DISPLAY_NUM=":99"
CLK_TCK=$(getconf CLK_TCK)
FAILURES=0

mkdir -p "$OUT"

start_xvfb() {
  pgrep -x Xvfb >/dev/null && return
  Xvfb "$DISPLAY_NUM" -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 &
  sleep 1
}

# Every process that belongs to capy: the UI, its WebKit helpers and the daemon.
capy_pids() {
  local ui=$1 pids=("$1") queue=("$1")
  while ((${#queue[@]})); do
    local pid=${queue[0]}
    queue=("${queue[@]:1}")
    for child in $(pgrep -P "$pid" || true); do
      [[ "$(cat "/proc/$child/comm" 2>/dev/null)" == WebKit* ]] || continue
      pids+=("$child")
      queue+=("$child")
    done
  done
  pids+=($(pgrep -x capyd || true))
  echo "${pids[@]}"
}

mem_mb() {
  local field=$1 total=0
  shift
  for pid in "$@"; do
    local kb
    kb=$(awk -v f="$field:" '$1 == f { print $2 }' "/proc/$pid/smaps_rollup" 2>/dev/null || echo 0)
    total=$((total + ${kb:-0}))
  done
  echo $((total / 1024))
}

cpu_ticks() {
  local total=0
  for pid in "$@"; do
    local t
    t=$(awk '{ print $14 + $15 }' "/proc/$pid/stat" 2>/dev/null || echo 0)
    total=$((total + t))
  done
  echo "$total"
}

breakdown() {
  for pid in "$@"; do
    printf '%s=%sMB ' "$(cat "/proc/$pid/comm" 2>/dev/null)" "$(mem_mb Pss "$pid")"
  done
}

wait_for_mark() {
  local log=$1 mark=$2
  for _ in $(seq 1 300); do
    grep -q "^mark $mark$" "$log" 2>/dev/null && return 0
    sleep 0.1
  done
  echo "timeout waiting for mark '$mark' (see $log)" >&2
  return 1
}

launch() {
  local log=$1
  shift
  env DISPLAY="$DISPLAY_NUM" LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 CAPY_BENCH=1 "$@" "$BIN" >"$log" 2>&1 &
  APP_PID=$!
}

stop_app() {
  kill "$APP_PID" 2>/dev/null || true
  wait "$APP_PID" 2>/dev/null || true
  sleep 0.5
}

gate() {
  local label=$1 value=$2 op=$3 limit=$4
  if awk -v v="$value" -v l="$limit" -v op="$op" 'BEGIN { exit !((op == "<=") ? v <= l : v >= l) }'; then
    echo "| $label | $value | $op $limit | ✅ |" >>"$OUT/gates.md"
  else
    echo "| $label | $value | $op $limit | ❌ |" >>"$OUT/gates.md"
    FAILURES=$((FAILURES + 1))
  fi
}

scenario_idle() {
  local log="$OUT/idle.log"
  launch "$log"
  wait_for_mark "$log" ready
  sleep 4
  local pids t0 t1 pss cpu
  read -ra pids <<<"$(capy_pids "$APP_PID")"
  t0=$(cpu_ticks "${pids[@]}")
  sleep 10
  t1=$(cpu_ticks "${pids[@]}")
  pss=$(mem_mb Pss "${pids[@]}")
  cpu=$(awk -v d=$((t1 - t0)) -v hz="$CLK_TCK" 'BEGIN { printf "%.2f", d / hz / 10 * 100 }')
  echo "idle: pss=${pss}MB cpu=${cpu}% $(breakdown "${pids[@]}")" | tee -a "$OUT/report.txt"
  gate "Idle PSS (MB)" "$pss" "<=" "${CAPY_BUDGET_IDLE_MB:-250}"
  gate "Idle CPU (%)" "$cpu" "<=" 0.5
  stop_app
}

scenario_startup() {
  local log="$OUT/startup.log" start end
  start=$(date +%s%N)
  launch "$log"
  wait_for_mark "$log" ready
  end=$(date +%s%N)
  local ms=$(((end - start) / 1000000))
  echo "startup: ${ms}ms" | tee -a "$OUT/report.txt"
  gate "Startup to ready (ms)" "$ms" "<=" 1500
  stop_app
}

main() {
  [[ -x "$BIN" ]] || { echo "missing $BIN: run cargo build --release" >&2; exit 1; }
  start_xvfb
  : >"$OUT/report.txt"
  printf '| Gate | Valor | Límite | |\n|---|---|---|---|\n' >"$OUT/gates.md"

  local scenarios=("$@")
  ((${#scenarios[@]})) || scenarios=(startup idle)
  for s in "${scenarios[@]}"; do
    "scenario_$s"
  done

  echo
  cat "$OUT/gates.md"
  ((FAILURES == 0)) || { echo "$FAILURES gate(s) failed" >&2; exit 1; }
}

main "$@"
