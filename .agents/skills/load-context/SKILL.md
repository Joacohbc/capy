---
name: load-context
description: Maps the area of capy a task touches to the exact .docs sections, glossary terms, decisions and action skill to read before coding. Use at the start of any task, and from code-reviewer/doc-editor to find which docs a diff can make stale.
---

# load-context

Read only what the task needs. Find the row(s) for the files or behavior you will touch, read those sections, then follow the linked skill.

Always read first: `AGENTS.md` (MUST / NEVER) and the `.docs/context.md` rows for the terms involved.

| Area (paths, flows) | Read | Decisions | Skill |
| --- | --- | --- | --- |
| Terminal emulation, frames (`crates/capy-term`, `app/src/terminal/{frame,renderer}.js`) | `.docs/daemon.md` §4 | D2 | `change-daemon-protocol` |
| Daemon, sessions, protocol (`crates/capyd`, `crates/capy-proto`, `crates/capy-host/src/{daemon,cmd/terminal}.rs`, `app/src-tauri/src/daemon.rs`) | `.docs/daemon.md`, `.docs/security.md` §1 | D3, D4 | `change-daemon-protocol` |
| Agent detection and notifications (`crates/capyd/src/agents.rs`, `app/src/agents/`) | `.docs/domain-model.md` §3, `.docs/daemon.md` §5 | D10 | `change-daemon-protocol` |
| Layout, spaces, tabs, floating panels (`app/src/layout/`) | `.docs/domain-model.md` §1 | D6, D7, D19 | `add-panel-kind` |
| Viewers and panel kinds (`app/src/viewers/`, `PanelFrame.svelte`, `App.svelte` `openFile`) | `.docs/domain-model.md` §1, `.docs/design.md` §4 | — | `add-panel-kind` |
| Editor, save, hot exit (`app/src/editor/`, `crates/capy-core/src/{fs,backups}.rs`, `crates/capy-host/src/cmd.rs`) | `.docs/domain-model.md` §2 | D9, D13 | `add-tauri-command` |
| Explorer, search, file index (`app/src/explorer/`, `app/src/search/`, `crates/capy-core/src/{files,search,index}.rs`) | `.docs/domain-model.md` §5 | D18 | `add-tauri-command` |
| Git panel (`app/src/git/`, `crates/capy-core/src/git.rs`, `crates/capy-host/src/cmd/git.rs`) | `.docs/domain-model.md` §4, `.docs/security.md` §4 | D11 | `add-tauri-command` |
| Palette and shortcuts (`app/src/palette/`, `app/src/keymap/`, `app/src/commands/`) | `.docs/manual.md` (atajos), `.docs/architecture.md` D8, D12 | D8, D12 | `add-command` |
| Settings and config files (`app/src/lib/settings.js`, `app/src/settings/`, `crates/capy-core/src/config.rs`) | `.docs/architecture.md` §3 | D16 | `add-setting` |
| Notes (`app/src/notes/`, `crates/capy-note`, `app/src-tauri/src/notes.rs`) | `.docs/notes.md`, `.docs/third-party.md` §3 | D21–D24 | `change-note-format` |
| Plugins (`plugins/`, `app/src/plugins/`, `crates/capy-host/src/plugins.rs`, `crates/capy-core/src/sysinfo.rs`) | `.docs/plugins.md`, `.docs/security.md` §2 | D5 | `add-builtin-plugin` |
| Visual style, tokens, fonts, icons (`app/src/theme.css`, `app/src/lib/Icon.svelte`, `app/scripts/icons.mjs`, `assets/`) | `.docs/design.md`, `.docs/third-party.md` §1–§2 | D14, D15, D26 | — |
| UI text and languages (`app/src/lib/i18n.js`, `locales/en.js`) | `.docs/i18n.md` | D25 | — |
| Themes (`crates/capy-core/src/theme.rs`, `app/src/lib/vscode-theme.js`, `app/src/editor/highlight.js`) | `.docs/design.md` §1, `.docs/third-party.md` §4 | D15, D26 | — |
| Self-update, focus, app icon, installer (`app/src-tauri/src/{update,focus,app_icon}.rs`, `install.sh`, `uninstall.sh`, `.github/`) | `.docs/releases.md` | D27, D28 | `run-local` |
| Shared UI commands, transports (`crates/capy-host`, `app/src-tauri/src/host.rs`) | `.docs/architecture.md` §2 | D42 | `add-tauri-command` |
| Browser UI (`crates/capy-web`, `app/src/lib/{ipc,web-transport,platform,links,viewport}.js`, phone input `app/src/terminal/{ime,touch}.js`) and remote access (`app/src-tauri/src/{webserve,webtunnel}.rs`, `app/src/lib/{WebServeModal.svelte,web-access.js,qr.js}`, `crates/capy-core/src/tunnel.rs`) | `.docs/web.md`, `.docs/security.md` §8 | D43, D47, D55 | `add-tauri-command` |
| Web launcher (`app/src-tauri/src/web.rs`, `app/src/lib/WebLauncher.svelte`) | `.docs/context.md` | — | `add-tauri-command` |
| Bench and performance (`bench/`, `app/src/lib/bench.js`) | `.docs/testing.md` §3, `.docs/product.md` §4 | D17 | `run-local` |
| Dependencies and copied code (`app/package.json`, `Cargo.toml`, `assets/fonts/`) | `.docs/third-party.md` | — | — |

## Docs a diff can make stale

When reviewing or finishing, every changed area above maps to its "Read" column: those sections must still be true after the change. Also:
- New term → `.docs/context.md`.
- New dependency, font, icon set or copied code → `.docs/third-party.md`.
- New user-visible behavior or shortcut → `.docs/manual.md` (and `README.md` / `README.es.md` if headline).

## Output

Report in 4–6 lines:
- the areas and `.docs/` sections read;
- the domain/architectural invariants and `Dn` decisions that constrain this task;
- the action skill(s) that apply;
- any contradiction between `.docs/` and code (the code wins; flag the doc for `doc-editor`).
