// Maps a VS Code color theme ({ type, colors }) onto capy's CSS custom properties.

const ANSI = ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"];

/** First defined VS Code color key wins for each capy variable. */
const MAPPING = {
  "--bg": ["editor.background"],
  "--bg-panel": ["sideBar.background", "editorGroupHeader.tabsBackground", "panel.background"],
  "--bg-elevated": ["quickInput.background", "editorWidget.background", "dropdown.background", "menu.background"],
  "--bg-hover": ["list.hoverBackground", "toolbar.hoverBackground"],
  "--bg-active": ["list.activeSelectionBackground", "list.inactiveSelectionBackground", "editor.selectionBackground"],
  "--bg-input": ["input.background"],
  "--border": ["panel.border", "sideBar.border", "editorGroup.border", "tab.border", "contrastBorder"],
  "--fg": ["foreground", "editor.foreground", "sideBar.foreground"],
  "--fg-muted": ["descriptionForeground", "tab.inactiveForeground", "editorLineNumber.foreground"],
  "--fg-active": ["list.activeSelectionForeground"],
  "--accent": ["focusBorder", "button.background", "activityBarBadge.background"],
  "--accent-fg": ["button.foreground", "activityBarBadge.foreground"],
  "--accent-text": ["textLink.foreground", "list.highlightForeground"],
  "--danger": ["errorForeground", "editorError.foreground"],
  "--warning": ["editorWarning.foreground", "list.warningForeground"],
  "--success": ["gitDecoration.addedResourceForeground", "terminal.ansiGreen"],
  "--tab-active-bg": ["tab.activeBackground", "editor.background"],
  "--tab-inactive-bg": ["tab.inactiveBackground", "editorGroupHeader.tabsBackground"],
  "--tab-active-border": ["tab.activeBorderTop", "tab.activeBorder", "focusBorder"],
  "--git-added": ["gitDecoration.addedResourceForeground"],
  "--git-modified": ["gitDecoration.modifiedResourceForeground"],
  "--git-deleted": ["gitDecoration.deletedResourceForeground"],
  "--git-untracked": ["gitDecoration.untrackedResourceForeground"],
  "--git-ignored": ["gitDecoration.ignoredResourceForeground"],
  "--git-conflict": ["gitDecoration.conflictingResourceForeground"],
  "--diff-inserted": ["diffEditor.insertedTextBackground", "diffEditor.insertedLineBackground"],
  "--diff-removed": ["diffEditor.removedTextBackground", "diffEditor.removedLineBackground"],
  "--term-bg": ["terminal.background", "panel.background", "editor.background"],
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
  "--bg": "#ffffff", "--bg-panel": "#f3f3f3", "--bg-elevated": "#ffffff", "--bg-hover": "#e8e8e8", "--bg-active": "#d6ebff",
  "--bg-input": "#ffffff", "--border": "#d4d4d4", "--fg": "#3b3b3b", "--fg-muted": "#717171", "--accent": "#005fb8",
  "--accent-fg": "#ffffff", "--accent-text": "#005fb8", "--term-bg": "#ffffff", "--term-fg": "#3b3b3b", "--term-cursor": "#000000",
  "--term-selection": "#add6ff", "--term-ansi-0": "#000000", "--term-ansi-1": "#cd3131", "--term-ansi-2": "#00bc00",
  "--term-ansi-3": "#949800", "--term-ansi-4": "#0451a5", "--term-ansi-5": "#bc05bc", "--term-ansi-6": "#0598bc",
  "--term-ansi-7": "#555555", "--term-ansi-8": "#666666", "--term-ansi-9": "#cd3131", "--term-ansi-10": "#14ce14",
  "--term-ansi-11": "#b5ba00", "--term-ansi-12": "#0451a5", "--term-ansi-13": "#bc05bc", "--term-ansi-14": "#0598bc",
  "--term-ansi-15": "#a5a5a5",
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
