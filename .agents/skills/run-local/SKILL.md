---
name: run-local
description: Build, test, benchmark, screenshot and launch an isolated temporary copy of capy + capyd (in /tmp/capy-test-*) without interfering with the user's running capy or capyd, cleaning up processes and temp files on exit.
---

# run-local

## Rules

- Never install toolchains on the host. Never call `docker` directly. Use `devcontainer-cli`.
- The repo is mounted at `/workspaces/capy` inside the container, not at the host path.
- **Never kill, restart or interfere with the user's running `capy` or `capyd`**: do not run `pkill -x capy`, `pkill -x capyd`, or `pkill -f`.
- **Always run local tests in an isolated temporary directory** (`/tmp/capy-test-XXXXXX`) with its own `XDG_RUNTIME_DIR` (`0700`), `XDG_STATE_HOME`, and `XDG_CONFIG_HOME`, spawning its own `target/release/capyd` + `target/release/capy`, and **cleaning up both processes and the temp folder when `capy` exits**.

## Launch an isolated instance (default when invoked as `/run-local`)

1. Ensure `plugins/` has no dirty test edits (`git status --short plugins/`).
2. Build in the devcontainer (**frontend first**: Tauri embeds `app/dist` and `include_dir!` embeds `plugins/`):

```bash
devcontainer-cli agent exec -w -- bash -lc 'builtin cd /workspaces/capy && cd app && pnpm build && cd .. && cargo build --release'
```

3. Launch an isolated `capyd` + `capy` pair on the host with automatic cleanup on exit:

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

  ./target/release/capy >/dev/null 2>&1
' >/dev/null 2>&1 &
disown
```

Because it is a local build (without `CAPY_RELEASE`), the window opens with the testing helmet icon, `WM_CLASS = "capy-testing"` and title `"capy (testing)"`. Closing the window triggers `cleanup`, which terminates only the isolated `capyd` and deletes `/tmp/capy-test-XXXXXX`.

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

- If a test modified a file under `plugins/`, restore it (`git checkout -- plugins/`): it would be baked into the binary.
- Generated icons (`app/public/icons/*`) come from `pnpm build`; do not commit them.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| "protocol mismatch" in the UI | Ensure you launched the isolated `capyd` from `target/release/capyd` with `XDG_RUNTIME_DIR="$TMP/runtime"`. |
| Plugin change not visible | Rebuild in order: `pnpm build` then `cargo build --release`. |
| Missing file icons | Run `pnpm build` (or `pnpm icons`). |
| Blank window / high CPU on NVIDIA | Ensure `CAPY_GPU_COMPOSITING` is not `1`. |

Details: `.docs/dev-environment.md`, `.docs/testing.md`.
