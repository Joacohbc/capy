---
name: capy-add-command
description: Add a palette command and optionally a default keyboard shortcut in capy, respecting the Super/Alt/Ctrl split, physical-key matching, contexts and keys.json overrides. Use when adding any user action reachable from the palette or the keyboard.
---

# capy-add-command

**Entry rule (D8):** Super belongs to the system, **Alt** to panels, **Ctrl** to tabs and the app. Shortcuts match the physical key (`KeyboardEvent.code`), so they behave the same on US and ES layouts. Every default is overridable in `~/.config/capy/keys.json`.

## Steps

1. **Register** in `App.svelte` next to the others: `commands.register("<area>.<action>", t("Área: acción"), run)`. Ids are dotted English (`pane.zoom`, `tab.reopen`, `app.checkUpdates`); titles are Spanish source text with `en.js` entries, prefixed by area like the existing ones («Paleta: …», «Espacio: …», «Git: …»).
2. **Logic** goes to a pure module (`layout/workspace.js`, `git/model.js`…) when it transforms state; the command just calls it.
3. **Default shortcut (optional):** add `{ key: "ctrl+shift+x", command: "<id>" }` to `DEFAULT_BINDINGS` in `app/src/keymap/keymap.js`.
   - Check Cinnamon conflicts: avoid `Alt+1..5`, `Ctrl+Alt+arrows`, any `Super+*`.
   - Check shell conflicts: plain `Alt+letter` and `Ctrl+letter` reach the terminal unless bound; bind them only when the action is worth stealing the key.
   - Use `when` for contexts (`resizeMode`, `!resizeMode`…); add `passthrough: true` only for bindings that must work even in key passthrough.
4. **Palette:** commands appear automatically with their chord (`keymap.chordFor`) and are ordered by recent use.

## Verification

- `app/src/keymap/keymap.test.js`: chord resolves to the command; `keys.json` override and `"-"` removal; no new entry in `conflicts()`.
- `pnpm test` (the i18n test fails if the title lacks an English entry).
- Manually or with `bench/drive.sh … key:<chord>` in the devcontainer (`capy-run-local`; never on the host) that the terminal still receives keys you did not bind.

## Docs

`.docs/manual.md` shortcut tables (the user manual owns the full list of shortcuts; update `README.md` / `README.es.md` only for essential shortcuts). New concept → `.docs/context.md`.
