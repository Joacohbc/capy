const ANSI_VARS = Array.from({ length: 16 }, (_, i) => `--term-ansi-${i}`);

/** Reads the terminal palette from CSS custom properties so themes stay in CSS. */
export function terminalPalette(root = document.documentElement) {
  const css = getComputedStyle(root);
  const read = (name) => css.getPropertyValue(name).trim();
  return {
    fg: read("--term-fg"),
    bg: read("--term-bg"),
    cursor: read("--term-cursor"),
    selection: read("--term-selection"),
    ansi: ANSI_VARS.map(read),
    fontFamily: read("--font-mono"),
    fontSize: parseFloat(read("--term-font-size")) || 14,
    lineHeight: parseFloat(read("--term-line-height")) || 1.25,
  };
}
