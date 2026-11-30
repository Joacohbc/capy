// Builds CodeMirror highlighting from a VS Code theme's TextMate tokenColors.
import { tags as t } from "@lezer/highlight";

/** Lezer tags and the TextMate scopes that color them, most specific first. */
export const TAG_SCOPES = [
  [[t.comment, t.lineComment, t.blockComment, t.docComment], ["comment"]],
  [[t.string, t.special(t.string), t.character], ["string"]],
  [[t.regexp], ["string.regexp", "string"]],
  [[t.escape], ["constant.character.escape", "string"]],
  [[t.number, t.integer, t.float], ["constant.numeric", "constant"]],
  [[t.bool, t.null, t.atom], ["constant.language", "constant"]],
  [[t.keyword, t.controlKeyword, t.moduleKeyword, t.operatorKeyword], ["keyword.control", "keyword"]],
  [[t.definitionKeyword, t.modifier], ["storage.type", "storage", "keyword"]],
  [[t.self], ["variable.language", "keyword"]],
  [[t.operator, t.punctuation], ["keyword.operator", "punctuation"]],
  [[t.function(t.variableName), t.function(t.propertyName), t.macroName], ["entity.name.function", "support.function"]],
  [[t.function(t.definition(t.variableName))], ["entity.name.function"]],
  [[t.typeName, t.className, t.namespace], ["entity.name.type", "entity.name.class", "support.type", "storage.type"]],
  [[t.definition(t.typeName)], ["entity.name.type", "entity.name.class"]],
  [[t.propertyName], ["variable.other.property", "support.type.property-name", "variable"]],
  [[t.variableName], ["variable", "variable.other"]],
  [[t.definition(t.variableName)], ["variable.other.constant", "variable"]],
  [[t.constant(t.variableName), t.standard(t.variableName)], ["variable.other.constant", "constant"]],
  [[t.tagName], ["entity.name.tag"]],
  [[t.attributeName], ["entity.other.attribute-name"]],
  [[t.attributeValue], ["string"]],
  [[t.heading], ["markup.heading", "entity.name.section"]],
  [[t.link, t.url], ["markup.underline.link", "string"]],
  [[t.emphasis], ["markup.italic"]],
  [[t.strong], ["markup.bold"]],
  [[t.meta, t.annotation], ["meta", "storage.type.annotation"]],
  [[t.invalid], ["invalid"]],
];

/** VS Code Dark+ colors, used when the theme has no tokenColors. */
export const DEFAULT_TOKENS = {
  comment: { foreground: "#6A9955" }, string: { foreground: "#CE9178" }, "constant.numeric": { foreground: "#B5CEA8" },
  "constant.language": { foreground: "#569CD6" }, keyword: { foreground: "#569CD6" }, "keyword.control": { foreground: "#C586C0" },
  "storage.type": { foreground: "#569CD6" }, "entity.name.function": { foreground: "#DCDCAA" }, "entity.name.type": { foreground: "#4EC9B0" },
  variable: { foreground: "#9CDCFE" }, "variable.other.constant": { foreground: "#4FC1FF" }, "entity.name.tag": { foreground: "#569CD6" },
  "entity.other.attribute-name": { foreground: "#9CDCFE" }, "markup.heading": { foreground: "#569CD6", fontStyle: "bold" },
  "keyword.operator": { foreground: "#D4D4D4" }, "constant.character.escape": { foreground: "#D7BA7D" }, "string.regexp": { foreground: "#D16969" },
  "markup.italic": { fontStyle: "italic" }, "markup.bold": { fontStyle: "bold" }, invalid: { foreground: "#F44747" },
};

/** Flattens tokenColors into `scope → settings`, later entries overriding earlier ones. */
export function scopeTable(tokenColors) {
  const table = {};
  for (const rule of tokenColors ?? []) {
    const scopes = Array.isArray(rule.scope) ? rule.scope : typeof rule.scope === "string" ? rule.scope.split(",") : [];
    for (const raw of scopes) {
      const scope = raw.trim();
      if (scope && !scope.includes(" ")) table[scope] = { ...table[scope], ...rule.settings };
    }
  }
  return table;
}

/** Looks up a scope with TextMate prefix semantics ("keyword.control" falls back to "keyword"). */
export function lookup(table, scope) {
  for (let s = scope; s; s = s.includes(".") ? s.slice(0, s.lastIndexOf(".")) : "") {
    if (table[s]) return table[s];
  }
  return null;
}

/** Returns specs for HighlightStyle.define: [{ tag, color, fontStyle, fontWeight, textDecoration }]. */
export function highlightSpecs(tokenColors) {
  const table = tokenColors?.length ? scopeTable(tokenColors) : DEFAULT_TOKENS;
  const specs = [];
  for (const [tagList, scopes] of TAG_SCOPES) {
    const settings = scopes.map((s) => lookup(table, s)).find(Boolean);
    if (!settings) continue;
    const style = settings.fontStyle ?? "";
    const spec = { tag: tagList };
    if (settings.foreground) spec.color = settings.foreground;
    if (style.includes("italic")) spec.fontStyle = "italic";
    if (style.includes("bold")) spec.fontWeight = "bold";
    if (style.includes("underline")) spec.textDecoration = "underline";
    if (style.includes("strikethrough")) spec.textDecoration = "line-through";
    if (Object.keys(spec).length > 1) specs.push(spec);
  }
  return specs;
}
