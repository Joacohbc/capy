// Maps a VS Code color theme ({ type, colors }) onto capy's CSS custom properties.

const ANSI = ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"];

/**
 * First defined VS Code color key wins for each capy variable.
 * Only code-facing colors come from the theme; the chrome keeps capy's neutral palette (.docs/design.md),
 * and the terminal background follows the card so panels look the same with any theme.
 */
const MAPPING = {
  "--git-added": ["gitDecoration.addedResourceForeground"],
  "--git-modified": ["gitDecoration.modifiedResourceForeground"],
  "--git-deleted": ["gitDecoration.deletedResourceForeground"],
  "--git-untracked": ["gitDecoration.untrackedResourceForeground"],
  "--git-ignored": ["gitDecoration.ignoredResourceForeground"],
  "--git-conflict": ["gitDecoration.conflictingResourceForeground"],
  "--gutter-added": ["editorGutter.addedBackground"],
  "--gutter-modified": ["editorGutter.modifiedBackground"],
  "--gutter-deleted": ["editorGutter.deletedBackground"],
  "--bracket-1": ["editorBracketHighlight.foreground1"],
  "--bracket-2": ["editorBracketHighlight.foreground2"],
  "--bracket-3": ["editorBracketHighlight.foreground3"],
  "--bracket-unmatched": ["editorBracketHighlight.unexpectedBracket.foreground"],
  "--diff-inserted": ["diffEditor.insertedTextBackground", "diffEditor.insertedLineBackground"],
  "--diff-removed": ["diffEditor.removedTextBackground", "diffEditor.removedLineBackground"],
  "--term-fg": ["terminal.foreground", "editor.foreground"],
  "--term-cursor": ["terminalCursor.foreground", "editorCursor.foreground"],
  "--term-selection": ["terminal.selectionBackground", "editor.selectionBackground"],
};
ANSI.forEach((name, i) => {
  MAPPING[`--term-ansi-${i}`] = [`terminal.ansi${name}`];
  MAPPING[`--term-ansi-${i + 8}`] = [`terminal.ansiBright${name}`];
});

/** Light-theme fallbacks for variables the theme leaves undefined. */
export const LIGHT_BASE = {
  "--term-fg": "#3b3b3b", "--term-cursor": "#000000", "--term-selection": "#add6ff",
  "--term-ansi-0": "#000000", "--term-ansi-1": "#cd3131", "--term-ansi-2": "#00bc00", "--term-ansi-3": "#949800",
  "--term-ansi-4": "#0451a5", "--term-ansi-5": "#bc05bc", "--term-ansi-6": "#0598bc", "--term-ansi-7": "#555555",
  "--term-ansi-8": "#666666", "--term-ansi-9": "#cd3131", "--term-ansi-10": "#14ce14", "--term-ansi-11": "#b5ba00",
  "--term-ansi-12": "#0451a5", "--term-ansi-13": "#bc05bc", "--term-ansi-14": "#0598bc", "--term-ansi-15": "#a5a5a5",
};

const isColor = (v) => typeof v === "string" && /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(v.trim());

export function isLightTheme(theme) {
  return theme?.type === "light" || theme?.type === "hcLight";
}

/** Returns `{ vars, light }` for a loaded theme; unknown or invalid colors are skipped. */
export function themeToCss(theme) {
  const colors = theme?.colors ?? {};
  const light = isLightTheme(theme);
  const vars = light ? { ...LIGHT_BASE } : {};
  for (const [cssVar, keys] of Object.entries(MAPPING)) {
    const key = keys.find((k) => isColor(colors[k]));
    if (key) vars[cssVar] = colors[key].trim();
  }
  return { vars, light };
}

let applied = [];

/** Applies variables on :root, clearing those set by the previous theme. */
export function applyThemeVars(vars, root = document.documentElement) {
  for (const name of applied) root.style.removeProperty(name);
  applied = Object.keys(vars);
  for (const [name, value] of Object.entries(vars)) root.style.setProperty(name, value);
}
