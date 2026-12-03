---
name: task
description: Work a task in capy end to end in four phases — plan (read-only context, acceptance criteria, tests first, contracts, Dn decisions), approve (branch, implement, green tests via test-runner), review (code-reviewer + domain subagents, fix blockers/majors, re-verify), and finish (doc-editor, systemic retrospective, atomic Conventional Commits).
argument-hint: "plan|approve|review|finish [task description]"
---

# task — `plan | approve | review | finish`

Run the phase named in `$ARGUMENTS` (`plan`, `approve`, `review`, or `finish`). Never skip a phase silently.

## plan (read-only — no branch, no code edits)

1. **Clarify scope & blockers:** confirm the goal with the user; if the task depends on an unsettled product, UX, or architectural decision, stop and ask before planning further.
2. **Load context & real code:** run `load-context` for all affected areas, read the action skill(s) it points to, and inspect the actual modules and callers that will change. Never plan from `.docs/` alone.
3. **Reproduce bugs:** for a bug fix, identify how to reproduce it (a failing Vitest test next to the module, a Rust unit/integration test in the crate, or deterministic steps).
4. **Design against capy invariants:**
   - Put new logic in a pure JS module or a Tauri-free crate (`capy-core`, `capy-note`, `capy-term`, `capy-proto`) so it can be unit-tested; keep `.svelte` files and `#[tauri::command]`s thin.
   - **Tests first:** list the cases (happy path, caps/limits, the invariant being protected).
   - List contracts touched: `PROTOCOL_VERSION`, frame format (`capy-term` + `frame.js`), `.capynote` v3/v4 format, plugin manifest/API/permissions, `settings.json` keys, shortcuts, `app/src/lib/locales/en.js` entries.
   - List docs to update (`load-context` → "Docs a diff can make stale").
   - Note any new structural decision to record as the next `Dn` row in `.docs/architecture.md` §5.
5. **Present the Task Card + Plan in chat** (`Task`, `Areas`, `Acceptance`, `Steps`, `Tests`, `Contracts`, `Docs`, `Decisions`, `Risks`, `Out of scope`) and wait for `/task approve`. Never commit plan files (if pausing across sessions, you may persist an ephemeral copy in `.docs/wayfinder/<slug>.md` and delete it on `finish`).

## approve (branch + implement + green tests)

1. **Check the working tree** (`git status`). Never stash, reset, or delete branches without asking.
2. **Branch:** create a branch from up-to-date `main` (`git fetch origin && git switch -c <type>/<short-slug> origin/main`), or stay on `main` only if the user explicitly asks to work directly on `main`.
3. **Implement the approved plan:** follow tests-first and the applicable project action skills (`add-tauri-command`, `change-daemon-protocol`, `add-panel-kind`, `add-command`, `add-setting`, `add-builtin-plugin`, `change-note-format`).
4. **Verify:** delegate to `test-runner` (frontend + Rust; include `cargo test -p capyd --test daemon` when the daemon changed, and `cd app && pnpm build` before `cargo test -p capy` when Tauri or `plugins/` changed) until everything is green.

## review (audit + remediate)

1. **Audit:** delegate to `code-reviewer` on the current diff (`git diff main...HEAD` or `git diff HEAD` if on `main`) plus every applicable domain subagent:
   - UI / tokens / layout change → `design-reviewer`
   - Terminal, editor, layout, or plugin timers → `perf-gate`
   - Daemon socket, process spawning, untrusted content, or plugin permissions → `security-auditor`
2. **Remediate:** fix every `critical`/`blocker` and `major` finding (and any `minor` worth addressing).
3. **Re-verify:** re-run `test-runner` (and any flagging domain subagent if needed) so the change stays green.

## finish (docs + retrospective + commit)

1. **Docs:** delegate to `doc-editor` to sync `.docs/*.md`, `.docs/context.md`, `.docs/manual.md`, `README.md` / `README.es.md`, `.docs/third-party.md`, `AGENTS.md`, and new `Dn` entries in `.docs/architecture.md` §5. Delete any ephemeral `.docs/wayfinder/<slug>.md` file if one was created.
2. **Retrospective:** classify any mistake, user correction, or misleading doc as **one-off** (do nothing) or **systemic** (likely to recur for another agent).
   - For systemic items only, propose the smallest effective fix in this order:
     1. Clarify the misleading sentence in the existing `.docs/` file.
     2. Add a mechanical test guarding the invariant.
     3. Add one line in the `.docs/` file that owns the topic.
     4. Last resort: add a rule to `AGENTS.md`.
3. **Commit:** prepare atomic Conventional Commits in English (`feat(scope): …`, `fix(scope): …`, `docs:`, `ci:`) explaining the *why*, with code + tests + docs together. Present a short summary (`Summary`, `Tests`, `Review`, `Docs`, `Retrospective`) and ask before committing or pushing (or opening a PR) unless the user already authorized it.
