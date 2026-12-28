---
name: capy-add-setting
description: Add a key to capy's settings.json with its default, validation, settings-panel entry, hot reload and documentation. Use when a behavior needs to be user-configurable.
---

# capy-add-setting

**Entry rule (D16):** configuration is JSON in `~/.config/capy/`, reloaded on save (`config-changed`), editable by hand. A setting must have a safe default so a missing or broken file never blocks startup.

## Steps

1. **Default:** add the dotted key (`area.name`, English) to `DEFAULT_SETTINGS` in `app/src/lib/settings.js`. Use `null` for "automatic / follow the system".
2. **Validation:** numeric ranges in `RANGES`; strings limited to a list or a check in `STRING_CHECKS`; `parseSettings` must fall back to the default for wrong types instead of throwing.
3. **Settings panel:** add an entry to `settingsSchema()` (`section`, `key`, `label`, `type`: `choice` | `boolean` | `number` | `font` | `theme` | `list` | `text` (one string, optional `placeholder`), `description`), all texts through `t()`.
4. **Apply:** react to the setting where it is consumed (CSS variable, component prop, or a Tauri command). If it can only take effect at startup (like `ui.language`), say so in the description; prefer live application.
5. **Writing from the UI** uses `config_set_key`, which keeps the file intact; a file with comments is not rewritten — the UI applies the value for the session and tells the user to edit it by hand.
6. Settings the Rust side needs are read through `ConfigStore` (`crates/capy-core/src/config.rs`); never cache them without listening to `config-changed`.

## Verification

- `app/src/lib/settings.test.js`: default, out-of-range value clamped or replaced, wrong type ignored.
- `pnpm test` (i18n test covers new labels and descriptions).

## Docs

`.docs/manual.md` → the `settings.json` example block and the section of the affected feature. `.docs/context.md` only if the setting introduces a new concept.
