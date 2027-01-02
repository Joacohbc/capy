// @vitest-environment happy-dom
import { createRawSnippet, mount, unmount } from "svelte";
import { expect, it } from "vitest";
import Sidebar from "@/layout/Sidebar.svelte";

it("has the folder and the branch in a line of their own, and nothing in its place without them", async () => {
  const children = createRawSnippet(() => ({ render: () => "<p>files</p>" }));
  const show = (props) => mount(Sidebar, { target: document.body, props: { width: 250, onResize: () => {}, children, ...props } });
  let shown = show({ place: { label: "capy · main", hint: "~/projects/capy · main" } });
  const place = document.querySelector(".place > span");
  expect([place.textContent, place.title, place.closest("header")]).toEqual(["capy · main", "~/projects/capy · main", null]);
  await unmount(shown);
  shown = show({ heading: createRawSnippet(() => ({ render: () => "<button>Explorer</button>" })), placeActions: children });
  expect([document.querySelector("header .titles").textContent.trim(), document.querySelector(".title"), document.querySelector(".place")]).toEqual(["Explorer", null, null]);
  await unmount(shown);
  shown = show({ title: "Git" });
  expect([document.querySelector(".place"), document.querySelector(".title").textContent]).toEqual([null, "Git"]);
  await unmount(shown);
});
