// capy-code: Code with line numbers. Write < as &lt;. label is a title and start the first number.
// <capy-code label="src/cache.js" start="12">const limit = 100;</capy-code>
capy.define("capy-code", {
  setup(el) {
    const lines = el.textContent.replace(/^\n+|\s+$/g, "").split("\n");
    const indent = Math.min(...lines.filter((line) => line.trim()).map((line) => line.match(/^ */)[0].length));
    const first = parseInt(el.getAttribute("start") ?? "1", 10) || 1;
    const rows = lines.map((line, i) => capy.make("span", { "data-line": first + i }, `${line.slice(Number.isFinite(indent) ? indent : 0)}\n`));
    el.replaceChildren(capy.make("pre", { tabindex: "0" }, capy.make("code", {}, ...rows)));
    capy.titled(el);
  },
});
