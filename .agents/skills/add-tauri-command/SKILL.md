---
name: add-tauri-command
description: Expose a new backend capability (filesystem, git, search, system, notes, external tool) to the capy UI as a Tauri command, with the logic in a Tauri-free crate and tests. Use when the WebView needs something it cannot do itself.
---

# add-tauri-command

**Entry rule:** the WebView never touches disk or processes. Every side effect is a `#[tauri::command]`, and the command is a thin adapter: the logic lives in `crates/capy-core` (or `capy-note`) where `cargo test` covers it without Tauri.

## Steps

1. **Logic in the crate.** Add a function to the right module of `crates/capy-core/src/` (`fs`, `files`, `git`, `search`, `index`, `config`, `state`, `backups`, `theme`, `sysinfo`) or create one and register it in `lib.rs`. Note-related logic goes to `crates/capy-note`.
   - Named `const` caps for anything that can grow (entries, matches, bytes, watched dirs).
   - External tools via `Command` with `argv`, never `sh -c`; call `capy_core::env::scrub_agent_markers(&mut cmd)`.
   - Writes to user files: expected version + `state::write_atomic`; deletes go to the `trash` crate.
2. **Adapter in `app/src-tauri/src/<area>.rs`:**
   - `#[tauri::command]` returning `Result<T, String>`; error text in **Spanish** (the UI shows it as-is).
   - Blocking work (disk walks, `/proc`, git, network) inside `tauri::async_runtime::spawn_blocking` from an `async` command.
   - Shared state through `app.manage(...)` in `main.rs` `setup`, read with `State<...>`.
   - Binary payloads: return/accept raw bytes (`tauri::ipc::Response`, raw request body) or stream with `Channel`; never base64 in JSON.
   - Validate every path or name from the UI (no `..`, names `[A-Za-z0-9_-]` where it is an identifier).
3. **Register** the function in `tauri::generate_handler![...]` in `app/src-tauri/src/main.rs`.
4. **Watchers/events:** if the UI must react to changes, emit an event (`fs-changed`, `file-changed`, `git-changed`, `config-changed` exist) from a capped `DirWatcher` instead of polling.
5. **Frontend:** call it with `invoke("name", { camelCaseArgs })` from the `.svelte` view or a small JS module; visible messages through `t()`.

## Verification

- `cargo test -p capy-core` (or the crate) with temp dirs: happy path, cap reached, invalid input rejected, external tool missing.
- If it writes files: expected-version conflict and atomicity.
- `cd app && pnpm test` when a JS module changed (i18n test checks new strings).

## Docs

- Behavior the user sees → `README.md`.
- New concept → `.docs/context.md`; rules or caps → the owning `.docs` section (`domain-model.md` §2/§4/§5, `security.md`).
- New crate dependency → `.docs/third-party.md` §5 with its license.
