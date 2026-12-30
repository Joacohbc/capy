// capy-compare: Options side by side. Each section has a label; add recommended to the one you suggest.
// <capy-compare><section label="SQLite" recommended>One file.</section><section label="Postgres">A server.</section></capy-compare>
capy.define("capy-compare", {
  setup(el) {
    for (const part of capy.sections(el)) {
      const tag = part.hasAttribute("recommended") ? [capy.make("span", { class: "tag" }, capy.text.recommended)] : [];
      part.prepend(capy.make("header", {}, capy.make("strong", {}, part.getAttribute("label") ?? ""), ...tag));
    }
  },
});
