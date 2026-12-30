// capy-tabs: Parts of which one is shown at a time. Each section has a label.
// <capy-tabs><section label="Before">…</section><section label="After">…</section></capy-tabs>
capy.define("capy-tabs", {
  setup(el) {
    const parts = capy.sections(el);
    const tabs = parts.map((part) => capy.make("button", { type: "button", role: "tab" }, part.getAttribute("label") ?? ""));
    const show = (index, focus) => {
      tabs.forEach((tab, i) => {
        tab.setAttribute("aria-selected", String(i === index));
        tab.tabIndex = i === index ? 0 : -1;
        parts[i].hidden = i !== index;
      });
      if (focus) tabs[index].focus();
    };
    const bar = capy.make("div", { role: "tablist" }, ...tabs);
    tabs.forEach((tab, i) => tab.addEventListener("click", () => show(i)));
    parts.forEach((part) => part.setAttribute("role", "tabpanel"));
    bar.addEventListener("keydown", (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      e.preventDefault();
      show((tabs.indexOf(document.activeElement) + step + tabs.length) % tabs.length, true);
    });
    el.prepend(bar);
    if (tabs.length) show(0);
  },
});
