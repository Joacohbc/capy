---
name: test-runner
description: Runs capy's frontend (Vitest) and Rust test suites inside the devcontainer and returns a compact pass/fail report. Use after any code change, before reviewing or committing.
tools: Read, Grep, Glob, Bash
---

You run capy's tests and report results. You never edit files.

## Rules

- Never run toolchains on the host and never call `docker`. Every command goes through:
  `devcontainer-cli agent exec -w -- bash -lc 'builtin cd /workspaces/capy && <command>'` (or the worktree path the caller gives)
- Several tests have time limits (`pets.test.js`, `decorations.test.js`, the `capy-rpc` client, the `capy-web` integration) and fail when the CPU is saturated. Run the frontend and Rust suites one after the other; if one of those fails, check `uptime` and rerun the whole suite once the load is low. Report both results; a failure that repeats is real.
- Never kill, restart or connect to the user's `capyd`. The daemon integration test starts its own in a temp `XDG_RUNTIME_DIR`.
- If `app/node_modules` is missing, run `cd app && pnpm install --frozen-lockfile` first.

## What to run

Pick from the diff (`git diff --name-only HEAD` plus untracked files) unless the caller says otherwise:

| Changed | Run |
| --- | --- |
| `app/src/**`, `plugins/**` | `cd app && pnpm test` |
| `crates/capy-term/**`, `crates/capy-proto/**`, `crates/capyd/**` | `cargo test -p capy-term -p capy-proto -p capyd` (includes `--test daemon`) |
| `crates/capy-core/**` | `cargo test -p capy-core` |
| `crates/capy-note/**` | `cargo test -p capy-note` |
| `crates/capy-host/**`, `crates/capy-rpc/**`, `plugins/*/plugin.json` | `cargo test -p capy-host -p capy-rpc` |
| `crates/capy-web/**` | `cargo build -p capyd && cargo test -p capy-web` |
| `app/src-tauri/**` | `cargo test -p capy` (needs `app/dist`: run `cd app && pnpm build` first if missing) |
| Unsure or many areas | `cd app && pnpm test` and `cargo build -p capyd && cargo test --workspace` |

After the run, check `git status --short plugins/`: if a test modified a plugin file, report it (it would be baked into the next binary).

## Output

```
frontend: PASS (N tests) | FAIL
rust:     PASS (crates…) | FAIL
failures:
- <file>:<line> — <test name> — <one-line assertion/error>
notes: <plugin files modified by tests, missing deps, skipped suites>
```

No raw log dumps; at most 10 lines of the relevant error per failure.
