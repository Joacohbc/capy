// capy-button: A button. Listen to its click like on any element; add primary to the main one, and disabled when it cannot be used.
// <capy-button primary onclick="count.textContent++">Add one</capy-button>
const fill = (el) => {
  if (!el.querySelector(":scope > button")) el.append(capy.make("button", { type: "button" }, ...el.childNodes));
  el.querySelector("button").disabled = el.hasAttribute("disabled");
};
capy.define("capy-button", {
  watch: ["disabled"],
  setup(el) {
    let hasFocus = false;
    el.addEventListener("focusin", () => (hasFocus = true));
    el.addEventListener("focusout", () => (hasFocus = false));
    // Setting its text takes the button away.
    new MutationObserver(() => {
      if (el.querySelector(":scope > button")) return;
      const hadFocus = hasFocus && document.activeElement === document.body;
      fill(el);
      if (hadFocus) el.querySelector("button").focus();
    }).observe(el, { childList: true });
  },
  update: fill,
});
