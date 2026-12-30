// capy-button: A button. Listen to its click like on any element; add primary to the main one, and disabled when it cannot be used.
// <capy-button primary onclick="count.textContent++">Add one</capy-button>
capy.define("capy-button", {
  watch: ["disabled"],
  setup(el) {
    const button = capy.make("button", { type: "button" }, ...el.childNodes);
    el.append(button);
  },
  update(el) {
    el.querySelector("button").disabled = el.hasAttribute("disabled");
  },
});
