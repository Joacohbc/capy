---
name: run-local
description: Build, test, benchmark, screenshot and relaunch capy inside the devcontainer without touching the host or the user's running capyd. Use whenever you need to compile, run tests, measure performance or see the app running.
---

# run-local

## Rules

- Never install toolchains on the host. Never call `docker` directly. Use `devcontainer-cli`.
- The repo is mounted at `/workspaces/capy` inside the container, not at the host path.
- **Never kill or restart `capyd`** without the user's explicit OK: it holds all their terminals and agents.
- Relaunching the UI on the host is allowed: `pkill -x capy` (never `pkill -f` with a path), then start `target/release/capy`.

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
| "protocol mismatch" in the UI | An older `capyd` is running. Ask the user before stopping it (`pkill -x capyd` closes their terminals). |
| Plugin change not visible | Rebuild in order: `pnpm build` then `cargo build --release`. |
| Missing file icons | Run `pnpm build` (or `pnpm icons`). |
| Blank window / high CPU on NVIDIA | Ensure `CAPY_GPU_COMPOSITING` is not `1`. |

Details: `.docs/dev-environment.md`, `.docs/testing.md`.
