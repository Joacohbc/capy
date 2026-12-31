// capy-checklist: Things the user can tick. The marks are lost when the board loads again.
// <capy-checklist><ul><li>Run the tests</li><li checked>Read the diff</li></ul></capy-checklist>
capy.define("capy-checklist", {
  setup(el) {
    const boxes = [...el.querySelectorAll("li")].map((item) => {
      const box = capy.make("input", { type: "checkbox" });
      box.checked = item.hasAttribute("checked");
      item.append(capy.make("label", {}, box, capy.make("span", {}, ...item.childNodes)));
      return box;
    });
    const count = capy.make("small", { role: "status" });
    const update = () => (count.textContent = `${boxes.filter((box) => box.checked).length}/${boxes.length}`);
    el.addEventListener("change", update);
    el.prepend(count);
    update();
  },
});
