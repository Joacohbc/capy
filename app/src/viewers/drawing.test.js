// @vitest-environment happy-dom
import { expect, it } from "vitest";
import { isOtherWidth, linkOf, showDrawing } from "@/viewers/drawing.js";

it("keeps the CSS of a drawing away from the rest of capy", () => {
  const box = document.createElement("div");
  document.body.append(box);
  const drawn = showDrawing(box, '<svg id="m"><style>#m{}</style><style>body{display:none}</style><a xlink:href="/x"><text>t</text></a></svg>');
  expect(document.querySelectorAll("svg, style").length, "nothing of it is in the document").toBe(0);
  expect(drawn.getRootNode().host.parentElement).toBe(box);
  expect(box.style.contain, "outside of the shadow tree, where the drawing cannot change it").toBe("paint");
  expect(showDrawing(box, "<p>no drawing</p>")).toBeNull();
  box.remove();
});

it("finds the link of a drawing, that the document does not see", () => {
  const box = document.createElement("div");
  document.body.append(box);
  const drawn = showDrawing(box, '<svg><a xlink:href="/x"><text>t</text></a><rect></rect></svg>');
  // As WebKit gives it to a listener outside of the shadow tree: the target is the host.
  const under = (selector) => linkOf({ target: box.firstChild, composedPath: () => [drawn.querySelector(selector), box.firstChild, box] });
  expect([under("text")?.getAttribute("href"), under("rect")]).toEqual(["/x", null]);
  box.remove();
});

it("fits again for another width, not for a scrollbar", () => {
  expect([isOtherWidth(300, 310), isOtherWidth(300, 0), isOtherWidth(300, 200), isOtherWidth(300, 400)]).toEqual([false, false, true, true]);
});
