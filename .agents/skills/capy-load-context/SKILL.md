---
name: capy-load-context
description: Maps the area of capy a task touches to the exact .docs sections, glossary terms, decisions and action skill to read before coding. Use at the start of any task, and from code-reviewer/doc-editor to find which docs a diff can make stale.
---

# capy-load-context

Read only what the task needs. Find the row(s) for the files or behavior you will touch, read those sections, then follow the linked skill.

Always read first: `AGENTS.md` (MUST / NEVER) and the `.docs/context.md` rows for the terms involved.

| Area (paths, flows) | Read | Decisions | Skill |
| --- | --- | --- | --- |
| Terminal emulation, frames (`crates/capy-term`, `app/src/terminal/{frame,renderer}.js`) | `.docs/daemon.md` §4 | D2, D37, D40 | `capy-change-daemon-protocol` |
| Daemon, sessions, protocol (`crates/capyd`, `crates/capy-proto`, `crates/capy-host/src/{daemon,cmd/terminal}.rs`, `app/src-tauri/src/daemon.rs`) | `.docs/daemon.md`, `.docs/security.md` §1 | D3, D4 | `capy-change-daemon-protocol` |
| Agent detection, conversations and notifications (`assets/agents/`, `crates/capy-agents/`, `crates/capyd/src/agents.rs`, `app/src/agents/`) | `.docs/domain-model.md` §3, `.docs/daemon.md` §5 | D10, D67 | `capy-change-daemon-protocol` |
| Layout, spaces, tabs, floating panels (`app/src/layout/`) | `.docs/domain-model.md` §1 | D6, D7, D19 | `capy-add-panel-kind` |
| Viewers and panel kinds (`app/src/viewers/`, `PanelFrame.svelte`, `App.svelte` `openFile`) | `.docs/domain-model.md` §1, `.docs/design.md` §4, `.docs/security.md` §3 | D38, D46 | `capy-add-panel-kind` |
| Editor, save, hot exit (`app/src/editor/`, `crates/capy-core/src/{fs,backups}.rs`, `crates/capy-host/src/cmd.rs`) | `.docs/domain-model.md` §2 | D9, D13 | `capy-add-tauri-command` |
| Explorer, search, file index (`app/src/explorer/`, `app/src/search/`, `crates/capy-core/src/{files,search,index}.rs`) | `.docs/domain-model.md` §5 | D18 | `capy-add-tauri-command` |
| Git panel (`app/src/git/`, `crates/capy-core/src/git.rs`, `crates/capy-host/src/cmd/git.rs`) | `.docs/domain-model.md` §4, `.docs/security.md` §4 | D11, D39 | `capy-add-tauri-command` |
| Palette and shortcuts (`app/src/palette/`, `app/src/keymap/`, `app/src/commands/`) | `.docs/manual.md` (atajos), `.docs/architecture.md` D8, D12 | D8, D12 | `capy-add-command` |
| Settings and config files (`app/src/lib/settings.js`, `app/src/settings/`, `crates/capy-core/src/config.rs`) | `.docs/architecture.md` §3 | D16 | `capy-add-setting` |
| Notes (`app/src/notes/`, `crates/capy-note`, `app/src-tauri/src/notes.rs`) | `.docs/notes.md`, `.docs/security.md` §3, `.docs/third-party.md` §5 | D21, D23, D24, D49–D54 | `capy-change-note-format` |
| Plugins (`plugins/`, `app/src/plugins/`, `crates/capy-host/src/plugins.rs`, `crates/capy-core/src/sysinfo.rs`) | `.docs/plugins.md`, `.docs/security.md` §2 | D5 | `capy-add-builtin-plugin` |
| Visual style, tokens, fonts, icons (`app/src/theme.css`, `app/src/lib/Icon.svelte`, `app/scripts/icons.mjs`, `assets/`) | `.docs/design.md`, `.docs/third-party.md` §1–§2 | D14, D15, D26 | — |
| UI text and languages (`app/src/lib/i18n.js`, `locales/en.js`) | `.docs/i18n.md` | D25 | — |
| Themes (`crates/capy-core/src/theme.rs`, `app/src/lib/vscode-theme.js`, `app/src/editor/highlight.js`) | `.docs/design.md` §1, `.docs/third-party.md` §4 | D15, D26 | — |
| Self-update, focus, app icon, installer (`app/src-tauri/src/{update,focus,app_icon}.rs`, `install.sh`, `uninstall.sh`, `.github/`) | `.docs/releases.md` | D27, D28, D72 | `capy-run-local` |
| Remote (SSH) spaces, workspace operations, synced layout (`crates/capy-rpc`, `crates/capy-core/src/{ssh,space_state}.rs`, `app/src/remote/`, `app/src-tauri/src/{remote,askpass,workspace}.rs`) | `.docs/architecture.md` §2–§3, `.docs/security.md` §7 | D30–D33, D41, D45 | `capy-add-tauri-command` |
| Pets and tiles (`app/src/pets/`, `crates/capy-core/src/petctl.rs`, `skills/pet-creator/`) | `.docs/domain-model.md` §6, `.docs/plugins.md` §2 | D29, D34–D36 | `capy-add-builtin-plugin` |
| Agent handoff to another space (`crates/capy-core/src/handoff.rs`, `crates/capy-host/src/cmd/handoff.rs`) | `.docs/domain-model.md` §3 | D44 | `capy-add-tauri-command` |
| Moving an agent's work to another machine (`skills/capy-move-to-machine/`) | `.docs/security.md` §7, `.docs/manual.md` | D59, D60 | — |
| Exposed dev ports, Cloudflare keyring config (`app/src-tauri/src/{portexpose,secrets}.rs`) | `.docs/web.md` §5, `.docs/security.md` §8 | D47, D48 | `capy-add-tauri-command` |
| Shared UI commands, transports (`crates/capy-host`, `app/src-tauri/src/host.rs`) | `.docs/architecture.md` §2 | D42 | `capy-add-tauri-command` |
| Browser UI (`crates/capy-web`, `app/src/lib/{ipc,web-transport,platform,links,viewport}.js`, phone input `app/src/terminal/{ime,touch}.js`) and remote access (`app/src-tauri/src/{webserve,webtunnel}.rs`, `app/src/lib/{WebServeModal.svelte,web-access.js,qr.js}`, `crates/capy-core/src/tunnel.rs`) | `.docs/web.md`, `.docs/security.md` §8 | D43, D47, D55 | `capy-add-tauri-command` |
| Browser panels and saved web panels (`app/src/browser/`, `crates/capy-core/src/browser/`, `crates/capy-host/src/cmd/browser.rs`, `app/src-tauri/src/browser.rs`) | `.docs/domain-model.md` §1, `.docs/web.md` §7, `.docs/security.md` §3, `.docs/manual.md` | D61 | `capy-add-tauri-command` |
| Opening pages and links (`app/src/browser/{BrowserDialog.svelte,followLink.js}`, `app/src/lib/{links,webUrl}.js`, `app/src-tauri/src/web.rs`) | `.docs/context.md`, `.docs/security.md` §3, `.docs/manual.md` | D53, D61 | `capy-add-tauri-command` |
| Bench and performance (`bench/`, `app/src/lib/bench.js`) | `.docs/testing.md` §3, `.docs/product.md` §4 | D17 | `capy-run-local` |
| Dependencies, toolchain, carpinote pin, copied code (`app/package.json`, `Cargo.toml`, `.capynote-rev`, `assets/fonts/`) | `.docs/third-party.md`, `.docs/dev-environment.md` §1 | D51 | `capy-best-practices` |

## Docs a diff can make stale

When reviewing or finishing, every changed area above maps to its "Read" column: those sections must still be true after the change. Also:
- New term → `.docs/context.md`.
- New font, icon set, copied code or library with a specific job → `.docs/third-party.md`.
- New user-visible behavior or shortcut → `.docs/manual.md` (and `README.md` / `README.es.md` if headline).

## Output

Report in 4–6 lines:
- the areas and `.docs/` sections read;
- the domain/architectural invariants and `Dn` decisions that constrain this task;
- the action skill(s) that apply;
- any contradiction between `.docs/` and code (the code wins; flag the doc for `doc-editor`).
