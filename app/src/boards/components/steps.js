// capy-steps: A sequence the user goes through with Previous and Next. Each section has a label.
// <capy-steps><section label="The request arrives">…</section><section label="It is checked">…</section></capy-steps>
capy.define("capy-steps", {
  setup(el) {
    const parts = capy.sections(el);
    const title = capy.make("strong", { "aria-live": "polite" });
    const back = capy.make("button", { type: "button" }, capy.text.previous);
    const next = capy.make("button", { type: "button", class: "primary" }, capy.text.next);
    let at = 0;
    const show = (index) => {
      const hadFocus = [back, next].find((button) => button === document.activeElement);
      at = index;
      parts.forEach((part, i) => (part.hidden = i !== at));
      title.textContent = `${at + 1}/${parts.length} · ${parts[at].getAttribute("label") ?? ""}`;
      back.disabled = at === 0;
      next.disabled = at === parts.length - 1;
      // A button that is disabled would lose the keyboard.
      if (hadFocus) (hadFocus.disabled ? (back.disabled ? next : back) : hadFocus).focus();
    };
    back.addEventListener("click", () => show(at - 1));
    next.addEventListener("click", () => show(at + 1));
    el.prepend(capy.make("header", {}, title, capy.make("div", {}, back, next)));
    if (parts.length) show(0);
  },
});
