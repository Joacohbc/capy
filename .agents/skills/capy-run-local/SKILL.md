---
name: capy-run-local
description: Build, test, benchmark, screenshot and launch capy — either an isolated temporary capy + capyd pair (in /tmp/capy-test-*, default) or the newly built capy UI attached to the user's existing capyd session when explicitly requested.
---

# capy-run-local

## Rules

- Never install toolchains on the host. Never call `docker` directly. Use `devcontainer-cli`.
- The repo is mounted at `/workspaces/capy` inside the container, not at the host path.
- **Never kill or restart `capyd` without asking**: it closes all the user's terminals and agents.
- **Default to an isolated instance** (`/tmp/capy-test-XXXXXX`) with its own `XDG_RUNTIME_DIR` (`0700`), `XDG_STATE_HOME`, and `XDG_CONFIG_HOME`, spawning its own `target/release/capyd` + `target/release/capy`, and **cleaning up both processes and the temp folder when `capy` exits**. Only relaunch the UI against the user's existing session when explicitly asked.
- **Keep the launched process alive**: command runners terminate non-daemon process groups when a command exits, so `nohup ... & disown` alone can die immediately. Launch the UI command as a persistent background task of your runner (Claude Code: `run_in_background`; Antigravity: `IsDaemon: true`) and verify with `pgrep -a capy` that `./target/release/capy` is running.

## Build (required before either launch mode)

1. Ensure `plugins/` has no dirty test edits (`git status --short plugins/`).
2. Build in the devcontainer (**frontend first**: Tauri embeds `app/dist` and `include_dir!` embeds `plugins/`):

```bash
devcontainer-cli agent exec -w -- bash -lc 'builtin cd /workspaces/capy && cd app && pnpm build && cd .. && cargo build --release'
```

## Mode 1: Launch an isolated `capy` + `capyd` instance (default)

Launch an isolated `capyd` + `capy` pair on the host as a persistent background task with automatic cleanup on exit:

```bash
bash -c '
  set -euo pipefail
  TMP=$(mktemp -d /tmp/capy-test-XXXXXX)
  mkdir -m 700 "$TMP/runtime"
  mkdir -p "$TMP/state" "$TMP/config"
  export XDG_RUNTIME_DIR="$TMP/runtime"
  export XDG_STATE_HOME="$TMP/state"
  export XDG_CONFIG_HOME="$TMP/config"

  ./target/release/capyd >/dev/null 2>&1 &
  DAEMON_PID=$!

  cleanup() {
    kill "$DAEMON_PID" 2>/dev/null || true
    for _ in $(seq 1 20); do kill -0 "$DAEMON_PID" 2>/dev/null || break; sleep 0.1; done
    kill -9 "$DAEMON_PID" 2>/dev/null || true
    rm -rf "$TMP"
  }
  trap cleanup EXIT INT TERM

  # Wait briefly for the isolated socket before starting the UI.
  for _ in $(seq 1 30); do [ -S "$XDG_RUNTIME_DIR/capy/capyd.sock" ] && break; sleep 0.1; done

  ./target/release/capy
'
```

Because it is a local build (without `CAPY_RELEASE`), the window opens with the testing helmet icon, `WM_CLASS = "capy-testing"` and title `"capy (testing)"`. Closing the window triggers `cleanup`, which terminates only the isolated `capyd` and deletes `/tmp/capy-test-XXXXXX`.

## Mode 2: Relaunch `capy` UI on the existing session (only when explicitly requested)

Use this mode **only** when the user explicitly asks to run the local build on their existing session, and **only** when `PROTOCOL_VERSION` has not changed (otherwise the new UI cannot talk to the running `capyd`).

1. Never kill `capyd`. Kill only the UI process with `pkill -x capy` (never `pkill -f` with paths).
2. Launch `./target/release/capy` as a persistent background task so it survives command exit and attaches to the user's running `capyd`:

```bash
pkill -x capy 2>/dev/null || true; sleep 0.4; exec ./target/release/capy
```

3. Verify with `pgrep -a capy` that `./target/release/capy` is running and the existing `capyd` was untouched.

## Commands

```bash
X() { devcontainer-cli agent exec -w -- bash -lc "builtin cd /workspaces/capy && $1"; }
```

| Goal | Command |
| --- | --- |
| Container missing | `devcontainer-cli agent create --modules rust,nodejs,pnpm,c-cpp --script .devcontainer-scripts/tauri-deps.sh:build` |
| Frontend deps | `X 'cd app && pnpm install'` |
| Frontend tests | `X 'cd app && pnpm test'` (one file: `pnpm vitest run src/layout/model.test.js`) |
| Rust tests | `X 'cargo test --workspace'` (one crate: `cargo test -p capy-note`) |
| Daemon integration | `X 'cargo test -p capyd --test daemon'` |
| Release build | `X 'cd app && pnpm build && cd .. && cargo build --release'` — **frontend first**: Tauri embeds `app/dist` and `include_dir!` embeds `plugins/` |
| Performance gates | `X 'bench/bench.sh'` or a subset: `bench/bench.sh idle latency` → `bench/results/gates.md` |
| Idle CPU / PSS | `X 'bench/idle.sh 5 30'` |
| Screenshot after actions | `X 'bench/drive.sh bench/results/shot.png key:ctrl+shift+p sleep:1 type:git'` |

`bench/results/` is git-ignored; never commit it.

## Before a release build

- If a test modified a file under `plugins/`, it would be baked into the binary. Look at `git diff -- <file>` and restore only that file (`git checkout -- <file>`); if it also holds task or user edits, undo just the test's change by hand.
- Generated icons (`app/public/icons/*`) come from `pnpm build`; do not commit them.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| "protocol mismatch" in the UI | Ensure you launched the isolated `capyd` from `target/release/capyd` with `XDG_RUNTIME_DIR="$TMP/runtime"`. |
| Plugin change not visible | Rebuild in order: `pnpm build` then `cargo build --release`. |
| Missing file icons | Run `pnpm build` (or `pnpm icons`). |
| Blank window / high CPU on NVIDIA | Ensure `CAPY_GPU_COMPOSITING` is not `1`. |

Details: `.docs/dev-environment.md`, `.docs/testing.md`.
