// @vitest-environment happy-dom
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@/icons/icons.js", () => ({
  loadIcons: async () => {},
  iconUrl: (name) => `/icons/${name}.svg`,
  setLightIcons: () => {},
}));

import PanelFrame from "@/layout/PanelFrame.svelte";

let shown = null;
let target = null;

const snippet = () => createRawSnippet(() => ({ render: () => "<span></span>" }));

function show(props = {}) {
  target = document.body.appendChild(document.createElement("div"));
  shown = mount(PanelFrame, {
    target,
    props: {
      title: "Pregunta",
      controls: snippet(),
      children: snippet(),
      ...props,
    },
  });
  flushSync();
  return target;
}

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  target = null;
  document.body.replaceChildren();
});

it("draws the panel icon as an svg colored with its tone token", () => {
  const root = show({ icon: { name: "question", tone: "--kind-question" } });
  const svg = root.querySelector("header svg");
  expect(svg).not.toBeNull();
  expect(svg.querySelector("path")).not.toBeNull();
  const styled = svg.closest('[style*="--kind-question"]') ?? root.querySelector('header [style*="--kind-question"]');
  expect(styled, "svg colored with --kind-question").not.toBeNull();
});

it("draws the secondary logo after the title, and nothing without it", () => {
  const root = show({
    title: "Pregunta",
    icon: { name: "question", tone: "--kind-question" },
    secondaryIcon: "/icons/claude.svg",
  });
  const header = root.querySelector("header");
  const title = header.querySelector(".title");
  const logo = header.querySelector('img[src="/icons/claude.svg"]');
  expect(title).not.toBeNull();
  expect(logo).not.toBeNull();
  expect(title.compareDocumentPosition(logo) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

  unmount(shown);
  shown = null;
  document.body.replaceChildren();
  const plain = show({ icon: { name: "question", tone: "--kind-question" } });
  expect(plain.querySelector('header img[src="/icons/claude.svg"]')).toBeNull();
  expect(plain.querySelector("header img")).toBeNull();
});
