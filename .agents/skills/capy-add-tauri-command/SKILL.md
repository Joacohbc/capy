---
name: capy-add-tauri-command
description: Expose a new backend capability (filesystem, git, search, system, notes, external tool) to the capy UI as a Tauri command, with the logic in a Tauri-free crate and tests. Use when the WebView needs something it cannot do itself.
---

# capy-add-tauri-command

**Entry rule:** the WebView never touches disk or processes. Every side effect is a `#[tauri::command]`, and the command is a thin adapter: the logic lives in `crates/capy-core` (or `capy-note`) where `cargo test` covers it without Tauri.

## Steps

1. **Logic in the crate.** Add a function to the right module of `crates/capy-core/src/` (`fs`, `files`, `git`, `search`, `index`, `config`, `state`, `backups`, `theme`, `sysinfo`) or create one and register it in `lib.rs`. Note-related logic goes to `crates/capy-note`.
   - Named `const` caps for anything that can grow (entries, matches, bytes, watched dirs).
   - External tools via `Command` with `argv`, never `sh -c`; call `capy_core::env::scrub_agent_markers(&mut cmd)`.
   - Writes to user files: expected version + `state::write_atomic`; deletes go to the `trash` crate.
2. **Workspace operation, if it must work in SSH spaces too** (explorer, editor, git, notes I/O, plugin data — almost always):
   - Add one line to `workspace_ops!` in `crates/capy-rpc/src/ops.rs` (`Variant => fn name(args) -> Out;`) and its body in `LocalWorkspace` (`crates/capy-rpc/src/local.rs`), calling the `capy-core` function. The remote side, the typed `Call`/`Reply` wire format and the worker dispatch follow from it.
   - Arguments and result must encode with `postcard`: no `#[serde(tag)]`, `untagged`, `flatten` or `skip_serializing_if` (mirror such types, like `RpcReadError`); derive `Clone, Serialize, Deserialize`.
   - Bump `WORKSPACE_RPC_VERSION` in `crates/capy-rpc/src/lib.rs` (the probe reinstalls `capyd` on mismatch) and add a case to the `server.rs` tests.
   - Periodic data for the sidebar is a `capy.watch` subscription (push, `capy_rpc::poll`), not a command polled from the UI; only read-style calls are `pollable`.
3. **Shared command (default): declare it once in `crates/capy-host` (D42).** Everything that is not tied to the desktop (windows, updates, SSH, notes, local apps) must work in `capy-web` too:
   - One line in `host_commands!` (`crates/capy-host/src/lib.rs`): `json|bytes|ordered fn name(arg: Type, …) -> Ok, Err;` (`bytes` = raw binary reply; `ordered` = a client's calls must run in order, like terminal input). Name types through `$crate::re::…`.
   - The body in `crates/capy-host/src/cmd.rs`: `pub fn name(st: &HostState, args…) -> Result<Ok, Err>`, blocking, thin; workspace operations are `st.workspaces.run(host, move |w| w.name(args))`. The error type needs `From<String>`.
   - Nothing else: Tauri (`app/src-tauri/src/host.rs`) and the JSON dispatcher (`capy_host::dispatch`) are generated from the same list; a signature mismatch does not compile.
   - Add a case to `crates/capy-host/tests/dispatch.rs` when the arguments or the reply have a new shape.
4. **Desktop-only command:** only then write a `#[tauri::command]` in `app/src-tauri/src/<area>.rs`, register it in the `generate_handler!` list in `main.rs` and add its name to `DESKTOP_ONLY` in `crates/capy-host/src/registry.rs`. The contract test (`crates/capy-host/tests/contract.rs`) fails for any `invoke("…")` declared nowhere.
5. **Rules for desktop-only adapters** (shared bodies follow the same spirit: Spanish errors, validated paths, no base64, bounded work):
   - Workspace operations take `ws: State<'_, Workspaces>` (`workspace.rs`), resolve it with `let ws = ws.get(host.as_deref())?;` and call it off the main thread, as `note_create` does in `notes.rs`; never `match host { local, remote }` by hand.
   - `#[tauri::command]` returning `Result<T, String>`; error text in **Spanish** (the UI shows it as-is).
   - Blocking work (disk walks, `/proc`, git, network) inside `tauri::async_runtime::spawn_blocking` from an `async` command.
   - Shared state through `app.manage(...)` in `main.rs` `setup`, read with `State<...>`.
   - Binary payloads: return/accept raw bytes (`tauri::ipc::Response`, raw request body) or stream with `Channel`; never base64 in JSON.
   - Validate every path or name from the UI (no `..`, names `[A-Za-z0-9_-]` where it is an identifier).
6. **Watchers/events:** if the UI must react to changes, emit an event (`fs-changed`, `file-changed`, `git-changed`, `config-changed` exist) from a capped `DirWatcher` instead of polling.
7. **Frontend:** call it with `invoke("name", { camelCaseArgs })` from the `.svelte` view or a small JS module; visible messages through `t()`.

## Verification

- `cargo test -p capy-host` (contract + dispatch) for any new or renamed command.
- `cargo test -p capy-core` (or the crate) with temp dirs: happy path, cap reached, invalid input rejected, external tool missing.
- If it writes files: expected-version conflict and atomicity.
- `cd app && pnpm test` when a JS module changed (i18n test checks new strings).

## Docs

- Behavior the user sees → `.docs/manual.md` (and `README.md` / `README.es.md` if headline).
- New concept → `.docs/context.md`; rules or caps → the owning `.docs` section (`domain-model.md` §2/§4/§5, `security.md`).
- New crate dependency → `capy-best-practices` §3 (and `.docs/third-party.md` §5 if it does a specific job).
