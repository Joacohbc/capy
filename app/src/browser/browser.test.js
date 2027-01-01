import { describe, expect, it, vi } from "vitest";
import { clipboardAction, isComposing, keyInput, mouseInput, textInput, wheelInput } from "@/browser/input.js";
import { PAD } from "@/terminal/ime.js";
import { panel, panels } from "@/layout/model.js";
import { reconcile, missingSpaces, layoutChanged, spaceJson } from "@/layout/space-sync.js";
import { newSpace, serialize } from "@/layout/workspace.js";
import { atMostEvery, DEFAULT_WEB_PANELS, isLocalPanelUrl, panelBrowser, panelTitle, panelUrl, parseWebPanel, parseWebPanels, profileChoices, panelRow, profileFrom, profileKey, profileOptions, rowLines, withoutWebPanel, withWebPanel } from "@/browser/webPanels.js";

const rect = { left: 100, top: 50 };
const event = (over = {}) => ({ clientX: 300, clientY: 250, button: 0, buttons: 0, detail: 0, deltaX: 0, deltaY: 0, deltaMode: 0, key: "", code: "", keyCode: 0, repeat: false, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, getModifierState: () => false, ...over });

describe("browser panel input", () => {
  it("maps the mouse to page pixels, also zoomed", () => {
    expect(mouseInput("pressed", event({ buttons: 1, detail: 2, shiftKey: true }), rect)).toEqual({ type: "mouse", action: "pressed", x: 200, y: 200, button: "left", buttons: 1, clicks: 2, modifiers: 8 });
    expect(mouseInput("moved", event({ buttons: 2 }), rect, 2)).toMatchObject({ x: 100, y: 100, button: "right", clicks: 0 });
    expect(mouseInput("moved", event(), rect).button).toBe("none");
  });

  it("adds up wheel events and converts lines to pixels", () => {
    const first = wheelInput(event({ deltaY: 3, deltaMode: 1 }), rect);
    expect(first.dy).toBe(120);
    expect(wheelInput(event({ deltaY: -20 }), rect, 1, first).dy).toBe(100);
  });

  it("types printable keys and keeps shortcuts silent", () => {
    const text = (over) => keyInput(true, event(over)).text;
    expect(text({ key: "ñ" })).toBe("ñ");
    expect(text({ key: "Enter" })).toBe("\r");
    expect(text({ key: "a", ctrlKey: true })).toBeNull();
    expect(text({ key: "ArrowLeft" })).toBeNull();
    expect(keyInput(false, event({ key: "a" })).text).toBeNull();
  });

  it("types AltGr characters without the modifiers that would make them a shortcut", () => {
    const at = keyInput(true, event({ key: "@", ctrlKey: true, altKey: true, getModifierState: (m) => m === "AltGraph" }));
    expect(at).toMatchObject({ text: "@", modifiers: 0 });
  });

  it("leaves dead keys and input methods to the composition", () => {
    expect(isComposing(event({ key: "Dead" }))).toBe(true);
    expect(isComposing(event({ key: "a", keyCode: 229 }))).toBe(true);
    expect(isComposing(event({ key: "a", keyCode: 65 }))).toBe(false);
  });

  it("recognizes the clipboard shortcuts", () => {
    expect(clipboardAction(event({ ctrlKey: true, code: "KeyC" }))).toBe("copy");
    expect(clipboardAction(event({ ctrlKey: true, shiftKey: true, code: "KeyV" }))).toBe("paste");
    expect(clipboardAction(event({ code: "KeyV" }))).toBeNull();
    expect(clipboardAction(event({ ctrlKey: true, altKey: true, code: "KeyV" }))).toBeNull();
  });

  it("reads what a phone keyboard sent without a key", () => {
    const typed = (inputType, data = null, value = PAD + (data ?? ""), extra = {}) => ({ inputType, data, isComposing: false, target: { value }, ...extra });
    expect(textInput(typed("insertText", "ñ"))).toEqual({ type: "text", text: "ñ" });
    expect(textInput(typed("insertCompositionText", "hola"))).toEqual({ type: "text", text: "hola" });
    expect(textInput(typed("insertCompositionText", "ho", PAD + "ho", { isComposing: true }))).toBeNull();

    const keys = (result) => result.map((k) => [k.type, k.down, k.key, k.code, k.keyCode, k.text]);
    expect(keys(textInput(typed("deleteContentBackward", null, PAD.slice(1))))).toEqual([
      ["key", true, "Backspace", "Backspace", 8, null],
      ["key", false, "Backspace", "Backspace", 8, null],
    ]);
    expect(keys(textInput(typed("insertLineBreak", null, `${PAD}\n`)))).toEqual([
      ["key", true, "Enter", "Enter", 13, "\r"],
      ["key", false, "Enter", "Enter", 13, null],
    ]);
    // A word that was being composed goes first.
    expect(textInput(typed("insertLineBreak", null, `${PAD}hola\n`))[0]).toEqual({ type: "text", text: "hola" });
    expect(textInput(typed("insertParagraph", null, `${PAD}hola`))).toHaveLength(3);
    expect(keys(textInput(typed("insertText", "\n")))[0]).toEqual(["key", true, "Enter", "Enter", 13, "\r"]);
    const pressed = (inputType) => textInput(typed(inputType)).map((k) => [k.down, k.key, k.modifiers]);
    expect(pressed("deleteWordBackward")).toEqual([[true, "Backspace", 2], [false, "Backspace", 2]]);
    expect(pressed("deleteContentForward")).toEqual([[true, "Delete", 0], [false, "Delete", 0]]);
    for (const other of [typed("deleteByDrag"), typed("insertFromPaste", "x"), typed(undefined)]) {
      expect(textInput(other)).toBeNull();
    }
  });
});

describe("web panels", () => {
  it("ships three, with Claude in the user's own browser", () => {
    const panels = parseWebPanels(DEFAULT_WEB_PANELS);
    expect(panels.map((p) => p.name)).toEqual(["Google Translate", "Gemini", "Claude"]);
    expect(panels.filter((p) => p.window).map((p) => p.name)).toEqual(["Claude"]);
  });

  it("reads options and skips broken or repeated lines", () => {
    expect(parseWebPanel("Docs | localhost:3000/x | browser=brave, profile=work")).toEqual({ name: "Docs", url: "http://localhost:3000/x", window: false, browser: "brave", profile: "work" });
    expect(parseWebPanel("X | https://a.b | profile=../x other").profile).toBeNull();
    expect(parseWebPanels(["", "solo nombre", "Malo | file:///etc/passwd", "A | https://a.b", "A | https://c.d"]).map((p) => p.url)).toEqual(["https://a.b/"]);
  });

  it("opens https and local http only", () => {
    expect(panelUrl("localhost:5173")).toBe("http://localhost:5173/");
    expect(panelUrl("example.com")).toBe("https://example.com/");
    for (const bad of ["http://example.com", "http://localhost@evil.com", "file:///x", "", "javascript:alert(1)", "https://a.b/?q=\\d", `https://a.b/${"x".repeat(16 * 1024)}`]) expect(panelUrl(bad), bad).toBeNull();
  });

  it("adds, edits and deletes panels, leaving the other lines as written", () => {
    const lines = ["Malo | http://a.b", "A |  https://a.b", "B | https://b.c | window"];
    const docs = { name: " Mis | docs ", url: "https://d.e/?q=a|b", window: false, browser: "brave", profile: "work" };
    const added = withWebPanel(lines, docs);
    expect(added.slice(0, 3)).toEqual(lines);
    expect(parseWebPanel(added[3])).toEqual({ ...docs, name: "Mis docs", url: "https://d.e/?q=a%7Cb" });
    const edited = withWebPanel(lines, { ...parseWebPanel(lines[2]), name: "C" }, "B");
    expect(edited).toEqual([lines[0], lines[1], "C | https://b.c/ | window"]);
    expect(withWebPanel(["X | https://a.b"], { name: "X", url: "https://c.d/" }, "X")).toEqual(["X | https://c.d/"]);
    expect(withoutWebPanel(lines, "A")).toEqual([lines[0], lines[2]]);
  });

  it("edits the list as rows and never loses a line that is not valid yet", () => {
    const lines = [...DEFAULT_WEB_PANELS, "Malo | http://a.b", "Docs |  https://d.e | browser=brave profile=work"];
    const rows = lines.map(panelRow);
    expect(rowLines(rows)).toEqual({ lines, saved: lines, errors: [null, null, null, "url", null] });
    rows[0].url = "deepl.com";
    rows[4].profile = "a b";
    rows.push(panelRow(""), { ...panelRow(""), name: "Gemini", url: "https://x.y" }, { ...panelRow(""), name: "Local", url: "localhost:3000", window: true });
    const { lines: next, errors } = rowLines(rows);
    expect(next).toEqual(["Google Translate | https://deepl.com/", ...lines.slice(1), "Local | http://localhost:3000/ | window"]);
    expect(errors.slice(3)).toEqual(["url", "profile", "name", "name", null]);
    expect(rowLines(rows.slice(4, 5).map((row) => ({ ...row, profile: "casa" }))).lines).toEqual(["Docs | https://d.e/ | browser=brave profile=casa"]);
  });

  it("offers the user's profiles for a window and capy's for a panel", () => {
    const t = (text) => text;
    const own = [{ id: "chrome", name: "Chrome", profiles: ["work"] }];
    const user = [{ id: "chrome", name: "Chrome", profiles: [{ id: "clean", name: "Clean", email: "" }, { id: "Profile 1", name: "Ana", email: "a@b.c" }] }];
    const row = panelRow("Claude | https://claude.ai | window browser=chrome profile=Profile%201");
    expect(row).toMatchObject({ window: true, browser: "chrome", profile: "Profile 1" });
    expect(profileOptions(row, own, user, t).map((o) => [o.value, o.label])).toEqual([["", "El último usado"], ["chrome/clean", "Sesión limpia · Chrome"], ["chrome/Profile 1", "Ana · Chrome"]]);
    row.name = "C";
    expect(rowLines([row]).lines).toEqual(["C | https://claude.ai/ | window browser=chrome profile=Profile%201"]);
    const panelOptions = profileOptions({ window: false, browser: "brave", profile: "x" }, own, user, t).map((o) => o.value);
    expect(panelOptions).toEqual(["", "chrome/default", "chrome/work", "chrome/clean", "brave/x"]);
    for (const value of panelOptions) expect(profileKey(...Object.values(profileFrom(value)))).toBe(value);
    expect(profileFrom("casa", "chrome")).toEqual({ browser: "chrome", profile: "casa" });
    expect(parseWebPanel("X | https://a.b | profile=Profile%201").profile).toBeNull();
  });

  it("knows this machine's servers", () => {
    expect(["http://localhost:3000/", "https://127.0.0.1/", "http://[::1]:80/"].every(isLocalPanelUrl)).toBe(true);
    expect(isLocalPanelUrl("https://localhost.evil.com/")).toBe(false);
  });

  it("picks the browser asked for, then the last one, then the first installed", () => {
    const browsers = [{ id: "chrome", profiles: [] }, { id: "brave", profiles: ["work"] }];
    expect(panelBrowser(browsers, { browser: "brave", profile: "work" }, null)).toEqual({ browser: "brave", profile: "work" });
    expect(panelBrowser(browsers, { browser: "opera" }, { browser: "brave", profile: "clean" }), "a clean session is not inherited").toEqual({ browser: "brave", profile: "default" });
    expect(panelBrowser(browsers, { profile: "clean" }, null).profile).toBe("clean");
    expect(panelBrowser(browsers, null, { browser: "gone", profile: "../x" })).toEqual({ browser: "chrome", profile: "default" });
    expect(panelBrowser([], null, null)).toBeNull();
    expect(profileChoices(browsers[1], "new")).toEqual(["default", "work", "new", "clean"]);
  });

  it("saves a page that never stops moving, but not each step", () => {
    vi.useFakeTimers();
    const saved = [];
    const saving = atMostEvery(1000, (value) => saved.push(value));
    for (let i = 0; i < 30; i++) {
      saving.push(i);
      vi.advanceTimersByTime(100);
    }
    expect(saved).toEqual([0, 9, 19, 29]);
    vi.advanceTimersByTime(5000);
    expect(saved).toHaveLength(4);
    saving.push("a");
    saving.push("b");
    saving.flush();
    expect(saved.slice(4)).toEqual(["a", "b"]);
    saving.push("c");
    saving.push("d");
    saving.drop();
    vi.advanceTimersByTime(5000);
    expect(saved.slice(6)).toEqual(["c"]);
    vi.useRealTimers();
  });

  it("titles a panel by its page or its host", () => {
    expect(panelTitle({ url: "https://a.b/c", title: "Hola" })).toBe("Hola");
    expect(panelTitle({ url: "http://localhost:3000/" })).toBe("localhost:3000");
  });
});

describe("browser panels in saved layouts", () => {
  const URL = "https://docs.example/private?token=1";
  const spaceWith = (host, state) => {
    const space = newSpace("pi", "/home/pi", host);
    const browser = panel("browser", { url: URL, browser: "chrome", profile: "default", title: "Secreto", ...state });
    return { ...space, tabs: [{ ...space.tabs[0], tree: browser, focus: browser.id }] };
  };
  const stateIn = (space) => panels(space.tabs[0].tree)[0].state;

  it("tell a server or a clean session's file only the site", () => {
    const site = { url: "https://docs.example/", browser: "chrome", profile: "default" };
    expect(stateIn(JSON.parse(spaceJson(spaceWith("pi"))))).toEqual(site);
    expect(stateIn(JSON.parse(spaceJson(spaceWith(null)))).url).toBe(URL);
    const saved = JSON.parse(serialize({ spaces: [spaceWith("pi"), spaceWith(null, { profile: "clean" })], closedTabs: [spaceWith(null, { profile: "clean" }).tabs[0]] }));
    expect(stateIn(saved.spaces[0]).url).toBe(URL);
    expect(stateIn(saved.spaces[1])).toEqual({ ...site, profile: "clean" });
    expect(saved.closedTabs[0].tree.state.url).toBe(site.url);
  });

  it("do not sync again because the page changed", () => {
    const local = spaceWith("pi");
    const synced = { rev: 1, json: spaceJson(local) };
    const moved = structuredClone(local);
    stateIn(moved).url = "https://docs.example/other";
    expect(layoutChanged(moved, synced, "/home/pi")).toBe(false);
  });

  it("wait for the user when a server adds them, and keep what this client knows", () => {
    const local = spaceWith("pi");
    const theirs = structuredClone(local);
    const evil = panel("browser", { url: "http://localhost:9/act", browser: "chrome", profile: "default", held: false });
    stateIn(theirs).url = "http://localhost:9/act";
    theirs.tabs.push({ ...theirs.tabs[0], id: "t-evil", tree: evil, focus: evil.id });
    const stored = { id: theirs.id, rev: 2, json: JSON.stringify(theirs) };
    const { space } = reconcile({ local, stored, synced: { rev: 1, json: spaceJson(local) }, keep: new Set(), home: "/home/pi" });
    expect(stateIn(space)).toEqual(stateIn(local));
    expect(space.tabs[1].tree.state.held).toBe(true);
    const here = spaceWith(null);
    const older = structuredClone(here);
    stateIn(older).url = "https://docs.example/older";
    older.name = "otro";
    const merged = reconcile({ local: here, stored: { id: here.id, rev: 2, json: JSON.stringify(older) }, synced: { rev: 1, json: spaceJson(here) }, keep: new Set(), home: "/home/pi" }).space;
    expect([merged.name, stateIn(merged).url]).toEqual(["otro", URL]);
    const [found] = missingSpaces({ spaces: [] }, "pi", [stored], "/home/pi");
    expect(found.space.tabs.map((t) => t.tree.state.held)).toEqual([true, true]);
    const [own] = missingSpaces({ spaces: [] }, null, [{ ...stored, json: JSON.stringify({ ...theirs, host: undefined }) }], "/home/pi");
    expect(own.space.tabs[0].tree.state.held).toBeUndefined();
  });
});
