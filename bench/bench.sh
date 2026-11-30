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
APP_PID=""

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
  pids+=($(live_daemons))
  echo "${pids[@]}"
}

# Containers without an init leave reaped-by-nobody zombies; only count live daemons.
live_daemons() {
  for pid in $(pgrep -x capyd || true); do
    [[ "$(awk '{ print $3 }' "/proc/$pid/stat" 2>/dev/null)" != Z ]] && echo "$pid"
  done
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

stop_daemon() {
  pkill -x capyd 2>/dev/null || true
  sleep 0.3
}

# Isolated state and socket so the bench never touches the user's real sessions.
export XDG_STATE_HOME="$OUT/state"
export XDG_RUNTIME_DIR="$OUT/runtime"
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"

reset_state() {
  stop_daemon
  rm -rf "$XDG_STATE_HOME"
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
  reset_state
  launch "$log"
  wait_for_mark "$log" terminal-ready
  sleep 8
  local pids t0 t1 pss cpu
  read -ra pids <<<"$(capy_pids "$APP_PID")"
  t0=$(cpu_ticks "${pids[@]}")
  sleep 20
  t1=$(cpu_ticks "${pids[@]}")
  pss=$(mem_mb Pss "${pids[@]}")
  cpu=$(awk -v d=$((t1 - t0)) -v hz="$CLK_TCK" 'BEGIN { printf "%.2f", d / hz / 20 * 100 }')
  echo "idle: pss=${pss}MB cpu=${cpu}% $(breakdown "${pids[@]}")" | tee -a "$OUT/report.txt"
  gate "Idle PSS (MB)" "$pss" "<=" "${CAPY_BUDGET_IDLE_MB:-250}"
  gate "Idle CPU (%)" "$cpu" "<=" 0.5
  stop_app
}

idle_pss_with() {
  local terminals=$1 log="$OUT/terminals-$1.log"
  reset_state
  launch "$log" CAPY_BENCH_TERMINALS="$terminals"
  wait_for_mark "$log" terminal-ready
  sleep 6
  local pids
  read -ra pids <<<"$(capy_pids "$APP_PID")"
  IDLE_PSS=$(mem_mb Pss "${pids[@]}")
  stop_app
}

scenario_terminals() {
  idle_pss_with 1
  local one=$IDLE_PSS
  idle_pss_with 8
  local eight=$IDLE_PSS
  local per
  per=$(awk -v a="$one" -v b="$eight" 'BEGIN { printf "%.1f", (b - a) / 7 }')
  echo "terminals: 1=${one}MB 8=${eight}MB per_terminal=${per}MB" | tee -a "$OUT/report.txt"
  gate "PSS per extra terminal (MB)" "$per" "<=" 3
}

scenario_editor() {
  local file="$OUT/big.rs"
  awk 'BEGIN { for (i = 1; i <= 50000; i++) printf "fn function_%d(value: u64) -> u64 { value * %d + 1 } // line %d\n", i, i, i }' >"$file"
  idle_pss_with 1
  local base=$IDLE_PSS log="$OUT/editor.log"
  reset_state
  launch "$log" CAPY_BENCH_OPEN="$file"
  wait_for_mark "$log" editor-ready
  sleep 6
  local pids
  read -ra pids <<<"$(capy_pids "$APP_PID")"
  local pss delta
  pss=$(mem_mb Pss "${pids[@]}")
  delta=$((pss - base))
  echo "editor: base=${base}MB with_50k_lines=${pss}MB delta=${delta}MB" | tee -a "$OUT/report.txt"
  gate "Editor 50k lines (MB)" "$delta" "<=" 60
  stop_app
}

scenario_flood() {
  local log="$OUT/flood.log" done_file="$OUT/flood.ms" go_file="$OUT/flood.go"
  reset_state
  rm -f "$done_file" "$go_file"
  launch "$log" CAPY_BENCH_CMD="clear; while [ ! -f $go_file ]; do sleep 0.05; done; s=\$(date +%s%N); yes 'lorem ipsum dolor sit amet 0123456789' | head -n 1000000; e=\$(date +%s%N); echo \$(( (e-s)/1000000 )) > $done_file"
  wait_for_mark "$log" terminal-ready
  sleep 1.5
  local pids peak=0
  read -ra pids <<<"$(capy_pids "$APP_PID")"
  touch "$go_file"
  for _ in $(seq 1 1200); do
    [[ -f "$done_file" ]] && break
    local pss
    pss=$(mem_mb Pss "${pids[@]}")
    ((pss > peak)) && peak=$pss
    sleep 0.05
  done
  local ms mbps
  ms=$(cat "$done_file" 2>/dev/null || echo 999999)
  mbps=$(awk -v ms="$ms" 'BEGIN { printf "%.1f", 39000000 / 1048576 / (ms / 1000) }')
  echo "flood: ${ms}ms (${mbps} MB/s) peak_pss=${peak}MB" | tee -a "$OUT/report.txt"
  gate "Flood throughput (MB/s)" "$mbps" ">=" 40
  stop_app
}

scenario_latency() {
  local log="$OUT/latency.log"
  reset_state
  launch "$log" CAPY_BENCH_LATENCY=60
  wait_for_mark "$log" terminal-ready
  for _ in $(seq 1 300); do grep -q '^mark latency-p95' "$log" && break; sleep 0.1; done
  local p95
  p95=$(awk '/^mark latency-p95/ { print $3 }' "$log")
  echo "latency: p95=${p95:-?}ms" | tee -a "$OUT/report.txt"
  gate "Keystroke latency p95 (ms)" "${p95:-999}" "<=" 16
  stop_app
}

scenario_reattach() {
  local log="$OUT/reattach.log"
  reset_state
  launch "$log" CAPY_BENCH_CMD="echo capy-marker-\$((6*7))"
  wait_for_mark "$log" expect-found 2>/dev/null || true
  sleep 1
  stop_app
  local ok=0
  launch "$OUT/reattach2.log" CAPY_BENCH_EXPECT="capy-marker-42"
  wait_for_mark "$OUT/reattach2.log" expect-found && ok=1
  echo "reattach: ok=$ok daemons=$(live_daemons | wc -l)" | tee -a "$OUT/report.txt"
  gate "Terminal survives UI restart" "$ok" ">=" 1
  stop_app
}

startup_ms() {
  local log=$1 start end
  start=$(date +%s%N)
  launch "$log"
  wait_for_mark "$log" terminal-ready
  end=$(date +%s%N)
  STARTUP_MS=$(((end - start) / 1000000))
}

scenario_startup() {
  reset_state
  local cold warm
  startup_ms "$OUT/startup-cold.log"
  cold=$STARTUP_MS
  stop_app
  startup_ms "$OUT/startup-warm.log"
  warm=$STARTUP_MS
  stop_app
  echo "startup: cold=${cold}ms warm=${warm}ms" | tee -a "$OUT/report.txt"
  gate "Startup without daemon (ms)" "$cold" "<=" 1500
  gate "Startup with daemon alive (ms)" "$warm" "<=" 1000
}

main() {
  [[ -x "$BIN" ]] || { echo "missing $BIN: run cargo build --release" >&2; exit 1; }
  start_xvfb
  : >"$OUT/report.txt"
  printf '| Gate | Valor | Límite | |\n|---|---|---|---|\n' >"$OUT/gates.md"

  local scenarios=("$@")
  ((${#scenarios[@]})) || scenarios=(startup idle terminals editor flood latency reattach)
  for s in "${scenarios[@]}"; do
    "scenario_$s"
  done

  stop_daemon
  echo
  cat "$OUT/gates.md"
  ((FAILURES == 0)) || { echo "$FAILURES gate(s) failed" >&2; exit 1; }
}

main "$@"
