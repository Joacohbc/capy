---
name: capy-add-builtin-plugin
description: Create or change a built-in capy plugin under plugins/ (sidebar section) with a minimal manifest, Rust-enforced permissions, bounded resources and tested parsers. Use for system/ports/docker/ai-usage style monitors or any new sidebar section.
---

# capy-add-builtin-plugin

**Entry rule (D5, D21, D29):** plugins are trusted ES modules that contribute **sidebar sections** through the `capy` API, or **pet kinds** as pure data (`contributes.pets`, no `index.js`; see `.docs/plugins.md` §2 and `skills/pet-creator`). If the feature needs a panel, binary I/O or editor keyboard handling, it is a native panel (`capy-add-panel-kind`), not a plugin.

## Steps

1. **Folder** `plugins/<id>/` where `<id>` matches `[a-z0-9-]{1,64}` and equals the manifest `id` (otherwise it is ignored).
2. **`plugin.json`:** `id`, `name`, `version`, `main` (`index.js`), `order` (lower = higher in the sidebar; existing ones use 10–40), `permissions`, `contributes.sidebar[{ id, title }]`.
   - Declare the minimum: `exec:<program>` per external binary, `system` for `/proc` samples and app icons, `terminal` to open terminals. Rust rejects undeclared `exec` and `system` calls.
   - Every new `exec:<program>` goes into `OPTIONAL` in `install.sh` with what it is for, so the installer warns when it is missing (`app/src/plugins/plugins.test.js` checks it).
3. **`index.js`:** `export function mount(section, el, capy)` returning a cleanup function.
   - Build DOM with `capy.kit` (`h`, `render`, `row`, `meter`, `chip`, `tabs`, `sparkline`…); styles come from `kit.css` tokens.
   - Polling only with `capy.every(ms, fn)` (paused while hidden, cleared on unmount). Never raw `setInterval`.
   - Respect `capy.section.mode` (`full` / `compact` / `rail`) and update with `onMode`; one-line summary in compact.
   - Text with `capy.t(spanish, english)`; external commands with `capy.exec(argv)` (no shell); terminals with `capy.terminal.open({ argv })`.
   - Bounded caches; `capy.storage` values ≤ 64 KB.
   - Heavy aggregation in a separate process the plugin `exec`s (pattern: `ai-usage/collect.mjs`), never in the UI heap.
4. **Pure parsing** in its own module (pattern: `docker-monitor/parse.js`) imported by `index.js` with a relative path (plugins are served from `capy-plugin://<id>/` on the desktop and `/capy-plugin/<key>/<id>/` in `capy-web`, so they do not use the app's `@/` alias nor absolute URLs).
5. **Build order:** `pnpm build` then `cargo build --release` — the folder is embedded with `include_dir!`. Restore any plugin file a test modified before building.

## Verification

- `app/src/plugins/plugins.test.js` for the parser.
- `cargo test -p capy-host` covers `builtin_manifests_parse_and_match_their_folders` and path containment.
- `perf-gate` (`idle`): no CPU in idle with the window hidden. `design-reviewer` for compact and rail modes.
- `security-auditor` when adding `exec:` permissions.

## Docs

`.docs/plugins.md` §5 (table of built-ins), `.docs/manual.md` (Módulos laterales), `.docs/third-party.md` if it ports code from elsewhere, and the `plugins.disabled` description in `settingsSchema()` if a new id appears.
