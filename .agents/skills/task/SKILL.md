---
name: task
description: Start, plan and finish a change in capy (start | plan | finish) — plans tests first, runs the verification subagents, syncs docs and prepares Conventional Commits. Use for any feature, fix or refactor.
---

# task — `start | plan | finish`

## start

1. If the task depends on a product or design decision nobody has made yet, stop and ask the user.
2. Make sure the tree is clean (`git status`). Branch off `main` only if the user asks for a branch; small changes go on `main` with the user's OK.
3. Run `load-context` for the areas involved and read the action skill it points to.
4. Bugs: reproduce first — write the failing test (Vitest next to the module, or Rust test in the crate) before touching the fix.
5. Agree on a short Task Card in chat: goal, areas, invariants at risk (from `AGENTS.md` MUST), tests, docs to update.

## plan

- Design against the real code: open the modules you will change; never plan from the docs alone.
- Put new logic in a pure JS module or a Tauri-free crate so it can be tested; keep `.svelte` and `#[tauri::command]` thin.
- **Tests first:** list the cases (happy path, limits, the invariant being protected).
- List contracts touched: `PROTOCOL_VERSION`, frame format, `.capynote` format, plugin manifest/API, `settings.json` keys, shortcuts, `en.js` entries.
- List docs to update (`load-context` → "Docs a diff can make stale").
- A new structural decision becomes a `Dn` row in `.docs/architecture.md` §5.
- Present the plan in chat. Never commit plan files.

## finish

1. Delegate to `test-runner` (frontend + Rust; add `cargo test -p capyd --test daemon` when the daemon changed).
2. UI change → `design-reviewer`. Terminal, editor, layout or plugin timers → `perf-gate`. Daemon socket, process spawning, untrusted content or plugin permissions → `security-auditor`.
3. Delegate to `code-reviewer` and fix what it confirms.
4. Delegate to `doc-editor` to sync `.docs/`, `context.md`, `README.md` and `AGENTS.md`.
5. **Retrospective:** was anything learned the hard way?
   - One-off → nothing to change.
   - Systemic → smallest effective fix, in this order: clarify a sentence in the owning doc > add a test that guards the invariant > add a line to the owning doc > last resort, a line in `AGENTS.md`.
6. Commit with Conventional Commits (`feat(scope): …`, English, explains the why), code + tests + docs together. Commit or push only when the user asks.
