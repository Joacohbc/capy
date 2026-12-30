// capy-callout: Something the user must not miss. kind is info, success, warning or danger; the label is optional.
// <capy-callout kind="warning" label="It deletes data">Make a copy first.</capy-callout>
capy.define("capy-callout", {
  setup(el) {
    if (!["info", "success", "warning", "danger"].includes(el.getAttribute("kind"))) el.setAttribute("kind", "info");
    el.setAttribute("role", "note");
    capy.titled(el);
  },
});
