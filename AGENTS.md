# AGENTS.md — capy

capy is a Linux desktop app: a terminal manager for AI coding agents plus a VS Code–style editor and git client, light on RAM and CPU, extensible with trusted plugins. One actor: the developer who owns the machine.
Stack: Tauri v2 + Svelte 5 + CodeMirror 6 (UI process `capy`), a Rust daemon `capyd` that owns every PTY, and terminal emulation in Rust (`alacritty_terminal`) drawn on a canvas.

This file holds the rules an agent must follow. Detailed documentation lives in `.docs/` (Spanish); the domain vocabulary is in `.docs/context.md`.

## Where to look

| Need | Read |
| --- | --- |
| Purpose, actor, v1 acceptance criteria, scope | `.docs/product.md` |
| Processes, crates, persistence paths, decisions D1–Dn | `.docs/architecture.md` |
| Workspace tree, editor buffer, agent state machine, git rules | `.docs/domain-model.md` |
| `capyd` lifecycle, `capy-proto` messages, `PROTOCOL_VERSION` | `.docs/daemon.md` |
| `.carpi` format, limits, staging, history | `.docs/notes.md` |
| Plugin manifest, permissions, `capy` API, built-in plugins | `.docs/plugins.md` |
| Design tokens, fonts, components, icons | `.docs/design.md` |
| UI languages (`t()` with Spanish keys) | `.docs/i18n.md` |
| Threat model and hardening | `.docs/security.md` |
| Layers, Rust/JS rules, imports, naming, commits | `.docs/code-conventions.md` |
| Devcontainer, build order, env vars, troubleshooting | `.docs/dev-environment.md` |
| Test suites, seams, performance gates | `.docs/testing.md` |
| CI, releases, self-update, installer | `.docs/releases.md` |
| Browser UI (`capy-web`), `hello`/features, reconnection | `.docs/web.md` |
| What comes from other projects (Material Icon Theme, Tabler, fonts, adapted code, licenses) | `.docs/third-party.md` |
| Domain vocabulary | `.docs/context.md` |
| User manual (shortcuts, settings, features) | `.docs/manual.md` (short intro in `README.md` / `README.es.md`) |

## Commands

Never install toolchains on the host and never call `docker` directly. Everything runs in the devcontainer, where the repo is mounted at `/workspaces/capy`:

```bash
devcontainer-cli agent exec -w -- bash -lc 'builtin cd /workspaces/capy && <command>'
```

| Task | Command |
| --- | --- |
| Frontend tests | `cd app && pnpm test` |
| Rust tests | `cargo test --workspace` (one crate: `cargo test -p capy-core`) |
| Daemon integration | `cargo test -p capyd --test daemon` |
| Build | `cd app && pnpm build` **then** `cargo build --release` (Tauri embeds `app/dist`; `include_dir!` embeds `plugins/`) |
| Performance gates | `bench/bench.sh [idle terminals editor flood latency reattach startup]` |
| Screenshot a UI state | `bench/drive.sh out.png key:ctrl+shift+p sleep:1` (Xvfb) |

Relaunching the UI on the host is fine with `pkill -x capy` (never `pkill -f` with paths). **Never kill or restart `capyd` without asking**: it closes all the user's terminals and agents.

## Architecture in five lines

- `capyd` is the sole owner of PTYs and terminal state; the UI can close, crash or reload and terminals survive.
- UI ↔ daemon talk only through `capy-proto` (length-prefixed `postcard`) over a `0600` Unix socket checked with `SO_PEERCRED`.
- Logic lives in Tauri-free crates (`capy-core`, `capy-note`, `capy-term`, `capy-proto`, `capy-agents`) and pure JS modules; `#[tauri::command]`s and `.svelte` files stay thin.
- UI commands are declared once in `crates/capy-host` (`host_commands!`) and served by every transport (D42); `app/src-tauri` keeps only the desktop-only ones (`DESKTOP_ONLY`). A new command goes to `capy-host` unless it only makes sense on the desktop; then the UI hides it behind a feature (`hasFeature()`, `.docs/web.md` §3) so `capy-web` never shows a button that fails.
- The WebView never touches disk or processes directly: every side effect is a Tauri command.
- Plugins are trusted ES modules with a manifest; Rust enforces their permissions.

## MUST

- **Protocol:** any change to `ClientMsg`, `DaemonMsg`, `SessionInfo`, `SpawnSpec` or `AgentSpec` that alters the `postcard` encoding bumps `PROTOCOL_VERSION` and is covered in `crates/capyd/tests/daemon.rs`. Skill `capy-change-daemon-protocol`.
- **Frames:** `capy-term`'s frame format and `app/src/terminal/frame.js` change together, with tests on both sides.
- **Workspace:** layout operations are pure functions in `app/src/layout/{model,workspace}.js`; moving a panel keeps its `id` and `state`.
- **Files:** user files are written with the expected version (`mtime + hash`) and atomically; deletes go to the trash. A modified buffer never hibernates or gets dropped silently.
- **Notes:** the `.carpi` format, limits, serializers and editor come from carpinote (`../capynote`: `carpinote-core`, `carpinote-history`, `packages/core-wasm`, `packages/editor`) linked temporarily by relative path (D51); warning thresholds live only in `carpinote-core` (format changes happen in carpinote); limits warn, only device-safety checks (unsafe paths, free disk space, insufficient free memory, lying zip headers, newer versions) and the 250 MiB transfer cap for notes on an SSH host block; unknown block, chip and `meta.json` fields are preserved; v3 output stays byte-stable (golden tests in carpinote). Capy keeps only the thin `CapyHost`/`CapyNotePanel` shell. Skill `capy-change-note-format`.
- **Destructive git actions** (discard, delete untracked, revert hunk, drop/clear stash, amend a pushed HEAD) ask for a red confirmation.
- **Processes:** spawn with `argv` via `Command`, never a shell string; scrub inherited agent markers.
- **i18n:** every visible string goes through `t("Spanish literal")` / `tn(...)` with its entry in `app/src/lib/locales/en.js` in the same change.
- **Design:** components use the tokens of `app/src/theme.css`; the VS Code theme only colors terminal, code, git and diffs. Interface icons come from `app/src/icons/catalog.js` (Tabler, D73), never from hand-written paths or characters.
- **Imports:** inside `app/src`, import only through the aliases `@/` (app/src), `@assets/` and `@plugins/`, always with the file extension; `app/src/imports.test.js` rejects relative imports.
- **Plugins:** timers through `capy.every`, capped caches, pure parsers with tests; run `pnpm build` before `cargo build`.
- **Third-party:** anything copied, bundled or adapted from another project, and every library capy delegates a specific job to, is recorded in `.docs/third-party.md` with its license.
- **Tests:** every bug fix ships with a test that reproduces it; new logic goes where it can be unit-tested.
- **Docs:** update the affected `.docs/` file and `.docs/context.md` in the same change; new structural decisions become a `Dn` row in `.docs/architecture.md`.

## NEVER

- Put UI logic in `capyd` or make the daemon restart itself on a UI update.
- Pass binary data (images, frames, note assets) as base64 or JSON over IPC.
- Render raw HTML from user files beyond the Markdown viewer's `sanitizeHtml` allowlist, except the HTML preview's `<iframe sandbox="">` + no-network CSP (D46, `.docs/security.md` §3) and the live part of an agent's board, in a WebKit process of its own without network or Tauri (D69); or let plugin URLs escape their folder.
- Hardcode colors or user-facing strings.
- Commit personal data, author machine paths, or references to private repositories: the repo is public.
- Commit generated or ephemeral files: `app/public/icons/*` (except `antigravity.svg`, `capynote.svg`), `app/dist`, `bench/results/`, `devcontainer.config.json`, `.dc_*/`, `.docs/wayfinder/`, `TODO.capynote`.

## Languages

- Code, identifiers, comments, logs, commits, `README.md`, `AGENTS.md`, skills, subagents: **English**.
- Error messages returned from Rust to the UI: **Spanish**.
- `.docs/*.md`, `README.es.md`, conversation: **Spanish** (standard neutral Spanish; no voseo or regionalisms).
- Commits follow Conventional Commits with a scope (`feat(notes):`, `fix(terminal):`, `docs:`, `ci:`) and explain the *why*.

## Skills (`.agents/skills/`)

| Skill | Use when |
| --- | --- |
| `capy-load-context` | Starting any task: maps the area you touch to the docs, decisions and skill to read |
| `capy-task` | `plan` / `approve` / `review` / `finish` workflow for any feature, fix or refactor; `judge`, `improve` and unattended `iterate` |
| `capy-fix` | Small, localized surgical fix (no new architecture, contract or security changes); escalates to `/capy-task plan` if larger |
| `capy-explain` | Read-only high-level explanation of a flow, module or diff with Mermaid diagrams |
| `capy-validate-idea` | Critically validate a raw product or technical idea against `.docs/` before coding |
| `capy-big-plan` | Multi-step initiative as a DAG of vertical slices (Stacked PRs + parallel `git worktree`s); `iterate` delivers it unattended |
| `capy-compress` | Removing duplication and bloat from `.docs/`, `AGENTS.md`, skills and agents |
| `capy-best-practices` | Updating or adding dependencies, moving the carpinote pin, toolchain and CI versions |
| `capy-research` | Answering stack questions from official docs at the versions capy uses |
| `capy-run-local` | Building, testing, benchmarking or relaunching capy |
| `capy-add-tauri-command` | Exposing a new backend capability to the UI |
| `capy-change-daemon-protocol` | Touching `capy-proto`, `capyd` sessions or agent detection |
| `capy-add-panel-kind` | Adding a viewer or a new kind of panel |
| `capy-add-command` | Adding a palette command and/or default shortcut |
| `capy-add-setting` | Adding a key to `settings.json` |
| `capy-add-builtin-plugin` | Creating or changing a plugin under `plugins/` |
| `capy-change-note-format` | Changing `.carpi` blocks, chips, limits or history |

## Subagents (`.agents/agents/`)

| Agent | Use when |
| --- | --- |
| `test-runner` | Running frontend/Rust tests in the devcontainer and reporting pass/fail |
| `code-reviewer` | Reviewing a diff against its SPEC and these invariants before committing |
| `task-judge` | Giving a PASS/FAIL verdict on a SPEC or branch, with evidence per criterion |
| `doc-editor` | Syncing `.docs/`, `context.md`, `README.md` and `AGENTS.md` with the code |
| `design-reviewer` | Checking a UI change visually under Xvfb against `.docs/design.md` |
| `perf-gate` | Measuring a change against the RAM/CPU/latency budgets |
| `security-auditor` | Auditing daemon socket, process spawning, untrusted content and plugin permissions |

## Workflow

- Standard task: `/capy-task plan` → `/capy-task approve` → `/capy-task review` → `/capy-task finish`
- Unattended, up to an open PR: `/capy-task iterate` (or `/capy-big-plan iterate` for several PRs)
- Verdict on a SPEC or branch: `/capy-task judge`
- Improvements by aspect against `.docs/`: `/capy-task improve`
- Small surgical fix: `/capy-fix`
- Multi-step / parallel initiative: `/capy-big-plan`
- Discovery & comprehension: `/capy-validate-idea`, `/capy-explain`
- Doc deduplication: `/capy-compress`
- Dependencies and toolchain: `/capy-best-practices`
- Questions about the stack: `/capy-research`

Reviewers (`code-reviewer`, `task-judge` and the domain subagents) run in a clean context with only the SPEC, `AGENTS.md`, `.docs/` and the diff, never the conversation: any accepted workaround must be written in the SPEC or `.docs/`.
