---
name: capy-add-panel-kind
description: Add a new viewer or panel kind to capy's layout (Space → Tab → split tree → Panel) so it opens, moves, restores and folds its header like the others. Use when a file type needs its own view or a new tool needs a panel.
---

# capy-add-panel-kind

**Entry rule:** every panel is `{ id, kind, state }` in a pure tree. A new kind is just a new `kind` string plus a component; the layout code stays generic. Moving or restoring a panel keeps `id` and `state`.

## Steps

1. **Routing.** File-based viewers: add the extensions to `EXT` in `app/src/viewers/kinds.js` (and `MIME` if served as bytes); `viewerFor()` then returns the new kind and `openFile` in `App.svelte` uses it. Files that should keep opening in the editor and only get a viewer through "Vista previa" go to `PREVIEW_ONLY` instead (`previewFor()`); either way add the kind to `VIEWER_KINDS`/`loadViewer` in `App.svelte`. Non-file panels: create them with `panel("<kind>", state)` from `layout/model.js` through a `workspace.js` operation.
2. **State.** Keep `state` small and JSON-serializable (path, scroll, selection, mode). It is persisted in `workspace.json` and validated by `sanitize()` on load — never store DOM, blobs or large text.
3. **Component.** Create `app/src/viewers/<Name>Viewer.svelte` using `ViewerShell.svelte` (header actions fold step by step when narrow), or a dedicated folder for a larger panel. Render it from the panel switch in `App.svelte`.
4. **Data.** Read bytes with `file_bytes` (raw bytes → blob URL); text with `file_read`. Reload on the `file-changed` event. Load heavy libraries lazily with `import()` (like `pdfjs-dist`).
5. **Memory.** Free resources when hidden or closed (destroy views, revoke blob URLs). Respect caps: no unbounded tables/pages in the DOM; virtualize.
6. **Untrusted content.** Never inject raw HTML from the file (Markdown goes through `sanitizeHtml` in `app/src/viewers/markdown.js`; the only exception is the sandboxed, no-network HTML preview of D46 in `app/src/viewers/html.js`); external links go through `openLink` (`app/src/lib/links.js`): a browser panel, or `open_url`.
7. **Icon.** Add the kind to `KIND_ICONS` in `app/src/layout/panelIcon.js`, with a name of `app/src/icons/catalog.js`; tab, header and palette take it from there.
8. **Look and text.** Tokens from `theme.css`; header buttons follow `design.md` §4; all strings through `t()` with `en.js` entries. Add a file icon mapping in `app/scripts/icons.mjs` only if Material Icon Theme lacks one (own SVG in `app/public/icons/`, tracked, and listed in `.gitignore` exceptions).

## Verification

- Vitest for the pure parts (`app/src/viewers/viewers.test.js`: routing by extension, parsing).
- `layout/workspace.test.js` if you added a workspace operation: move between tabs/spaces keeps id/state; serialize → sanitize round trip.
- `design-reviewer` (screenshot under Xvfb, narrow header) and `perf-gate` (`idle`, plus RAM with a large file).

## Docs

`.docs/domain-model.md` §1 (kinds list), `.docs/context.md` («Tipo de panel»), `.docs/manual.md` (Visores), `.docs/third-party.md` if a library or icon was added.
