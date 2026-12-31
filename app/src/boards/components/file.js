// capy-file: A link that opens a file in capy, at a line or from line to end. The path is relative to the folder of the Space.
// <capy-file path="src/cache.js" line="12" end="20"></capy-file>
capy.define("capy-file", {
  setup(el) {
    const path = el.getAttribute("path") ?? "";
    const number = (name) => parseInt(el.getAttribute(name), 10) || undefined;
    const [line, end] = [number("line"), number("end")];
    const button = capy.make("button", { type: "button" }, ...(el.childNodes.length ? el.childNodes : [`${path}${line ? `:${line}` : ""}${end ? `-${end}` : ""}`]));
    button.addEventListener("click", () => capy.send({ type: "open", path, line, end }));
    el.append(button);
  },
});
