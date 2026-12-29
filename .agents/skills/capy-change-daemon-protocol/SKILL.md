---
name: capy-change-daemon-protocol
description: Change the capy-proto messages, capyd session handling, terminal frames or agent detection without breaking running daemons or users' terminals. Use for any edit under crates/capy-proto, crates/capyd, crates/capy-term, crates/capy-host/src/daemon.rs or app/src-tauri/src/daemon.rs.
---

# capy-change-daemon-protocol

**Entry rule:** `capyd` owns every PTY and must stay minimal. No UI logic goes into it, and nothing may force users to lose terminals unless the protocol truly changed — in which case the version says so.

## Decide the compatibility impact first

`postcard` encodes enum variants by index and struct fields by order. So:

| Change | `PROTOCOL_VERSION` |
| --- | --- |
| Add/remove/reorder a variant of `ClientMsg` or `DaemonMsg` | **Bump** |
| Add/remove/reorder a field in any message, `SessionInfo`, `SpawnSpec`, `AgentSpec`, `AgentState` | **Bump** |
| Behavior change inside `capyd` with identical messages | No bump |
| Frame byte layout (`capy-term/src/frame.rs`) | No bump, but `app/src/terminal/frame.js` changes in the same commit |

Prefer designs that avoid a bump (for example, reuse `SetAgents` instead of a new config message).

## Steps

1. Edit `crates/capy-proto/src/lib.rs`; bump `PROTOCOL_VERSION` if the table says so.
2. Handle it in `crates/capyd/src/server.rs` (`handle`) and `session.rs`. Keep per-session work inside the `catch_unwind` pump; never panic on client input — answer `DaemonMsg::Error { req, message }`.
3. Client side: `crates/capy-host/src/daemon.rs` (`DaemonClient::dispatch`, `send`; shared by desktop and `capy-web`) and the commands in `crates/capy-host/src/cmd/terminal.rs`. Events reach the UI through the session's `capy_host::Channel`. How the desktop reaches an SSH host's daemon is `app/src-tauri/src/daemon.rs` (`SshDaemon`, a `DaemonEndpoint`).
4. Coalescing: output notifies with one `Dirty` per batch (`claim_notification`); do not add per-chunk events.
5. Agent detection: names, commands and state rules are data in `assets/agents/<id>.json` (crate `capy-agents`, D67); a rule change needs a real screen in `crates/capy-agents/tests/screens/` and a new `rulesVersion`, not a protocol bump. Pure state in `agents.rs::Tracker` with simulated `Instant`s; user overrides come from `agents.json` via `SetAgents`.
6. If you bumped the version: update the note in `.docs/manual.md` (Agentes section) that tells users to close an older `capyd`; the updater already compares `capyd --protocol-version`.

## Verification

- `cargo test -p capy-proto -p capy-term -p capyd` and `cargo test -p capyd --test daemon` (real daemon in a temp `XDG_RUNTIME_DIR`): add a case for the new message, plus reconnect/version-mismatch if relevant.
- Frames: golden tests in `crates/capy-term/src/tests.rs` and `app/src/terminal/terminal.test.js`.
- `perf-gate` subagent for anything on the output path (flood, latency, reattach).
- **Never** stop the user's running `capyd` to test; the integration test spawns its own.

## Docs

`.docs/daemon.md` (message tables, version, lifecycle), `.docs/domain-model.md` §3 for agent states, `.docs/context.md` for new terms.
