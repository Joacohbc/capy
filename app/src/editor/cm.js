// CodeMirror pieces shared by editor and diff panels: the theme built from CSS variables and
// lazy language lookup by file name.
import { EditorView } from "@codemirror/view";
import { HighlightStyle, LanguageDescription, syntaxHighlighting } from "@codemirror/language";
import { highlightSpecs } from "@/editor/highlight.js";
import { fileName } from "@/editor/session.js";

export function cmTheme(highlight, tokenColors) {
  return [
    EditorView.theme({
      "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--fg)", fontSize: "var(--editor-font-size, 14px)" },
      ".cm-scroller": { fontFamily: "var(--font-editor, var(--font-mono))", lineHeight: "1.5" },
      ".cm-gutters": { backgroundColor: "var(--bg)", color: "var(--fg-muted)", border: "none" },
      ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--fg) 5%, transparent)" },
      ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--fg)" },
      ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--term-cursor)", borderLeftWidth: "2px" },
      "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": { backgroundColor: "var(--term-selection) !important" },
      ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--term-selection) 50%, transparent)" },
      ".cm-panels": { backgroundColor: "var(--bg-panel)", color: "var(--fg)" },
      ".cm-panels input, .cm-panels button": { color: "var(--fg)" },
      ".cm-textfield": { backgroundColor: "var(--bg-input, var(--bg))", border: "1px solid var(--border)" },
      ".cm-button": { backgroundImage: "none", backgroundColor: "var(--bg-active)", border: "1px solid var(--border)" },
      ".cm-webLink": { textDecoration: "underline dotted color-mix(in srgb, currentColor 60%, transparent)", textUnderlineOffset: "3px" },
      ".cm-shownLine": { backgroundColor: "color-mix(in srgb, var(--accent) 16%, transparent)", boxShadow: "inset 2px 0 0 var(--accent)" },
      ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--warning) 35%, transparent)" },
      ".cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, var(--accent) 50%, transparent)" },
      ".cm-tooltip": { backgroundColor: "var(--bg-elevated)", border: "1px solid var(--border)" },
      ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--bg-active)", color: "var(--fg)" },
      ".cm-foldPlaceholder": { backgroundColor: "var(--bg-active)", border: "none", color: "var(--fg-muted)" },
      ".cm-matchingBracket": { backgroundColor: "color-mix(in srgb, var(--accent) 30%, transparent)", outline: "none" },
      ".cm-changedLine": { backgroundColor: "color-mix(in srgb, var(--git-added, #73c991) 12%, transparent) !important" },
      ".cm-deletedChunk, .cm-merge-a .cm-changedLine": { backgroundColor: "color-mix(in srgb, var(--git-deleted, #c74e39) 14%, transparent) !important" },
      ".cm-changedText": { background: "color-mix(in srgb, var(--git-added, #73c991) 30%, transparent) !important" },
      ".cm-merge-a .cm-changedText, .cm-deletedChunk .cm-deletedText": { background: "color-mix(in srgb, var(--git-deleted, #c74e39) 35%, transparent) !important" },
      ".cm-git-gutter": { width: "6px" },
      ".cm-git-gutter .cm-gutterElement": { position: "relative", padding: "0" },
      ".cm-git-added::before, .cm-git-modified::before": { content: '""', position: "absolute", left: "1px", top: "0", bottom: "0", width: "3px" },
      ".cm-git-added::before": { backgroundColor: "var(--gutter-added)" },
      ".cm-git-modified::before": { backgroundColor: "var(--gutter-modified)" },
      ".cm-git-deleted::after, .cm-git-deletedBelow::after": { content: '""', position: "absolute", left: "0", zIndex: "1", borderLeft: "5px solid var(--gutter-deleted)", borderTop: "4px solid transparent", borderBottom: "4px solid transparent" },
      ".cm-git-deleted::after": { top: "-4px" },
      ".cm-git-deletedBelow::after": { bottom: "-4px" },
      ".cm-bracket-1, .cm-bracket-1 *": { color: "var(--bracket-1) !important" },
      ".cm-bracket-2, .cm-bracket-2 *": { color: "var(--bracket-2) !important" },
      ".cm-bracket-3, .cm-bracket-3 *": { color: "var(--bracket-3) !important" },
      ".cm-bracket-unmatched, .cm-bracket-unmatched *": { color: "var(--bracket-unmatched) !important" },
      ".cm-indent-1": { backgroundColor: "color-mix(in srgb, var(--bracket-1) 5%, transparent)" },
      ".cm-indent-2": { backgroundColor: "color-mix(in srgb, var(--bracket-2) 6%, transparent)" },
      ".cm-indent-3": { backgroundColor: "color-mix(in srgb, var(--bracket-3) 6%, transparent)" },
      ".cm-merge-spacer": { backgroundColor: "color-mix(in srgb, var(--fg) 4%, transparent)" },
    }, { dark: !document.documentElement.dataset.light }),
    highlight ? syntaxHighlighting(HighlightStyle.define(highlightSpecs(tokenColors))) : [],
  ];
}

/** Resolves `{ name, support }` for a path, loading the grammar on demand. */
export async function languageFor(path) {
  const { languages } = await import("@codemirror/language-data");
  const desc = LanguageDescription.matchFilename(languages, fileName(path));
  if (!desc) return null;
  return { name: desc.name, support: await desc.load() };
}
