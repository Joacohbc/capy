// capy-progress: A bar from 0 to max (100 by default), with a label. Change its value attribute to move it.
// <capy-progress value="7" max="12" label="Migrated files"></capy-progress>
capy.define("capy-progress", {
  watch: ["value", "max", "label"],
  setup(el) {
    el.append(capy.make("div", {}, capy.make("span"), capy.make("b")), capy.make("progress"));
  },
  update(el) {
    const number = (name, fallback) => (Number.isFinite(parseFloat(el.getAttribute(name))) ? parseFloat(el.getAttribute(name)) : fallback);
    const max = Math.max(number("max", 100), 1e-9);
    const value = Math.min(Math.max(number("value", 0), 0), max);
    const label = el.getAttribute("label") ?? "";
    const bar = el.querySelector("progress");
    bar.max = max;
    bar.value = value;
    bar.setAttribute("aria-label", label);
    el.querySelector("span").textContent = label;
    el.querySelector("b").textContent = `${Math.round((value / max) * 100)}%`;
  },
});
