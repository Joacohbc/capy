// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => {
  const page = { getViewport: ({ scale }) => ({ width: 100 * scale, height: 200 * scale }), render: () => ({ promise: Promise.resolve(), cancel() {} }), cleanup() {} };
  return { invoke: vi.fn(), doc: { numPages: 3, getPage: async () => page, destroy: async () => {} } };
});
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, listen: async () => () => {}, isWebMode: () => false, isTauriRuntime: () => true }));
vi.mock("@/icons/icons.js", () => ({ loadIcons: async () => ({}), iconUrl: () => null }));
vi.mock("pdfjs-dist/legacy/build/pdf.mjs", () => ({ GlobalWorkerOptions: {}, getDocument: () => ({ promise: Promise.resolve(mocks.doc) }) }));
vi.mock("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url", () => ({ default: "" }));

import PdfViewer from "@/viewers/PdfViewer.svelte";

let shown = null;
beforeEach(() => {
  globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
  mocks.invoke.mockReset().mockResolvedValue(new Uint8Array([1]));
});
afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
});

it("labels the page and zoom buttons as icons", () => {
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(PdfViewer, { target, props: { path: "/a.pdf", relativePath: "a.pdf" } });
  flushSync();
  for (const label of ["Página anterior", "Página siguiente", "Alejar", "Acercar"]) {
    const button = target.querySelector(`button[aria-label="${label}"]`);
    expect(button, label).not.toBeNull();
    expect(button.title, label).toBe(label);
    expect(button.querySelector("svg path")?.getAttribute("d"), label).toMatch(/^M/);
  }
});
