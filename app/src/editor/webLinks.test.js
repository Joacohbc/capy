// @vitest-environment happy-dom
import { Text } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { linksIn, webLinks } from "@/editor/webLinks.js";

const DOC = "a https://a.b/c, z";
const URL = "https://a.b/c";
const TITLE = "Ctrl + clic para abrir";
let target;
let view;

beforeEach(() => {
  target = document.body.appendChild(document.createElement("div"));
});

afterEach(() => {
  view?.destroy();
  view = null;
  target.remove();
  document.body.replaceChildren();
});

function mount(onOpen = vi.fn()) {
  view = new EditorView({ doc: DOC, parent: target, extensions: [webLinks(TITLE, onOpen)] });
  vi.spyOn(view, "dispatch").mockImplementation(() => {});
  return view;
}

function mouse(element, extra = {}) {
  element.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, clientX: 10, clientY: 10, ...extra }));
}

describe("editor web links", () => {
  it("underlines the addresses of the visible text with their title", async () => {
    mount();
    await vi.waitFor(() => expect(target.querySelectorAll(".cm-webLink")).toHaveLength(1));
    const link = target.querySelector(".cm-webLink");
    expect(link.textContent).toBe(URL);
    expect(link.getAttribute("title")).toBe(TITLE);
  });

  it("opens the link when Ctrl + click lands inside it", async () => {
    const onOpen = vi.fn();
    mount(onOpen);
    await vi.waitFor(() => expect(target.querySelector(".cm-webLink")).not.toBeNull());
    mouse(target.querySelector(".cm-webLink"), { ctrlKey: true });
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onOpen).toHaveBeenCalledWith(URL);
  });

  it("opens the one under the pointer among several", async () => {
    const onOpen = vi.fn();
    view = new EditorView({ doc: "https://a.b https://c.d\nhttps://e.f", parent: target, extensions: [webLinks(TITLE, onOpen)] });
    await vi.waitFor(() => expect(target.querySelectorAll(".cm-webLink")).toHaveLength(3));
    for (const link of target.querySelectorAll(".cm-webLink")) mouse(link, { ctrlKey: true });
    expect(onOpen.mock.calls.flat()).toEqual(["https://a.b", "https://c.d", "https://e.f"]);
  });

  it("does not open when Ctrl + click lands outside the link", async () => {
    const onOpen = vi.fn();
    mount(onOpen);
    await vi.waitFor(() => expect(target.querySelector(".cm-webLink")).not.toBeNull());
    mouse(target.querySelector(".cm-line"), { ctrlKey: true });
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("does not open on a plain click inside the link", async () => {
    const onOpen = vi.fn();
    mount(onOpen);
    await vi.waitFor(() => expect(target.querySelector(".cm-webLink")).not.toBeNull());
    mouse(target.querySelector(".cm-webLink"));
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("leaves out an address that the visible range cuts", () => {
    const doc = Text.of(["https://a.b/c https://d.e/long", "https://f.g"]);
    const uris = (from, to) => linksIn(doc, [{ from, to }]).map(({ uri }) => uri);
    expect(uris(0, 25)).toEqual(["https://a.b/c"]);
    // Folded right after it, as in a tag: it is whole.
    expect(linksIn(Text.of(['<a href="https://a.b">x</a>']), [{ from: 0, to: 22 }]).map(({ uri }) => uri)).toEqual(["https://a.b"]);
    expect(uris(0, 30)).toEqual(["https://a.b/c", "https://d.e/long"]);
    expect(uris(0, doc.length)).toEqual(["https://a.b/c", "https://d.e/long", "https://f.g"]);
  });

  it("does not take the address written inside one that began before the visible range", () => {
    const text = "https://a.b/web/https://x.y/z https://c.d";
    const doc = Text.of([text]);
    const uris = (from) => linksIn(doc, [{ from, to: doc.length }]).map(({ uri }) => uri);
    expect(uris(16)).toEqual(["https://c.d"]);
    expect(uris(20)).toEqual(["https://c.d"]);
    expect(uris(30)).toEqual(["https://c.d"]);
    expect(linksIn(Text.of(["https://a.b/web/https://x.y/z"]), [{ from: 16, to: 29 }])).toEqual([]);
  });
});
