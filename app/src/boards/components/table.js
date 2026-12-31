// capy-table: A table that sorts when a header is pressed. Add filter for a box that hides the rows without that text.
// <capy-table filter><table><thead><tr><th>File</th><th>Lines</th></tr></thead><tbody><tr><td>a.js</td><td>12</td></tr></tbody></table></capy-table>
const amount = (text) => {
  const [, sign, digits] = text.match(/^([-+]?)(\d[\d.,]*)\D*$/) ?? [];
  if (!digits) return null;
  const plain = /^\d{1,3}(,\d{3})+(\.\d+)?$/.test(digits) ? digits.replaceAll(",", "") : digits.replace(",", ".");
  const value = Number(sign + plain);
  return Number.isNaN(value) ? null : value;
};
capy.define("capy-table", {
  setup(el) {
    const body = el.querySelector("tbody");
    const heads = [...el.querySelectorAll("thead th")];
    if (!body) return;
    // A narrow panel scrolls the table, not the box that filters it.
    const table = body.closest("table");
    const frame = capy.make("div");
    table.replaceWith(frame);
    frame.append(table);
    const textOf = (row, index) => row.cells[index]?.textContent.trim() ?? "";
    const order = (a, b) => {
      const [x, y] = [a, b].map(amount);
      return x !== null && y !== null ? x - y : a.localeCompare(b, undefined, { numeric: true });
    };
    heads.forEach((head, index) => {
      const button = capy.make("button", { type: "button" }, ...head.childNodes);
      head.append(button);
      button.addEventListener("click", () => {
        const down = head.getAttribute("aria-sort") === "ascending";
        heads.forEach((other) => other.removeAttribute("aria-sort"));
        head.setAttribute("aria-sort", down ? "descending" : "ascending");
        const rows = [...body.children].sort((a, b) => order(textOf(a, index), textOf(b, index)));
        body.append(...(down ? rows.reverse() : rows));
      });
    });
    if (!el.hasAttribute("filter")) return;
    const box = capy.make("input", { type: "search", placeholder: capy.text.filter, "aria-label": capy.text.filter });
    box.addEventListener("input", () => {
      const wanted = box.value.trim().toLowerCase();
      for (const row of body.children) row.hidden = !row.textContent.toLowerCase().includes(wanted);
    });
    el.prepend(box);
  },
});
