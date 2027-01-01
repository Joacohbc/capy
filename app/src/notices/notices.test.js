// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setLang } from "@/lib/i18n.js";
import NoticeBell from "@/notices/NoticeBell.svelte";
import { placeOf, readSeen, saveSeen, takeNoticeFromUrl, unseenNotices } from "@/notices/notices.js";

const NOTICES = [
  { id: "c", at: 1_800_000_200, kind: "question", title: "Un agente te pregunta", text: "¿Postgres?", tab: "t2" },
  { id: "b", at: 1_800_000_100, kind: "message", title: "claude", text: "<b>Listo</b>", tab: "gone" },
  { id: "a", at: 1_800_000_000, kind: "agent", title: "codex terminó", text: "main › api", tab: "t1" },
];
const WS = { spaces: [{ id: "s", name: "main", tabs: [{ id: "t1" }, { id: "t2" }] }] };

describe("the last notices", () => {
  it("counts those after the last one that was seen", () => {
    expect([unseenNotices(NOTICES, "c"), unseenNotices(NOTICES, "a"), unseenNotices(NOTICES, null), unseenNotices(NOTICES, "older"), unseenNotices([], null)]).toEqual([0, 2, 3, 3, 0]);
  });

  it("remembers what was seen, and goes on without storage", () => {
    const kept = new Map();
    const storage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) };
    saveSeen("b", storage);
    expect(readSeen(storage)).toBe("b");
    const blocked = { getItem: () => { throw new Error(); }, setItem: () => { throw new Error(); } };
    saveSeen("b", blocked);
    expect(readSeen(blocked)).toBe(null);
  });

  it("tells where it comes from while its tab is open", () => {
    const labelFor = (tab) => tab.id.toUpperCase();
    expect(placeOf(WS, NOTICES[0], labelFor)).toEqual({ space: "main", tab: "T2" });
    expect(placeOf(WS, NOTICES[1], labelFor)).toBe(null);
    expect(placeOf(null, NOTICES[0], labelFor)).toBe(null);
  });

  it("takes the notice out of the address and leaves the rest", () => {
    const replaceState = vi.fn();
    const where = { location: { href: "https://capy.example.com/?a=1&notice=n1#token=x" }, history: { state: null, replaceState } };
    expect(takeNoticeFromUrl(where)).toBe("n1");
    expect(String(replaceState.mock.calls[0][2])).toBe("https://capy.example.com/?a=1#token=x");
    expect(takeNoticeFromUrl({ location: { href: "https://capy.example.com/" } })).toBe(null);
  });
});

describe("the bell", () => {
  let shown;
  afterEach(() => {
    unmount(shown);
    document.body.replaceChildren();
  });
  const press = (node) => { node.click(); flushSync(); };

  it("shows them, goes to one that is open, and text is never markup", () => {
    setLang("es");
    const [onOpen, onSeen, onClear] = [vi.fn(), vi.fn(), vi.fn()];
    shown = mount(NoticeBell, { target: document.body, props: { notices: NOTICES, unseen: 2, placeOf: (notice) => placeOf(WS, notice, (tab) => tab.id), onOpen, onSeen, onClear } });
    flushSync();
    const bell = document.querySelector(".bell");
    expect(bell.getAttribute("aria-label")).toContain("2");
    press(bell);
    expect(onSeen).toHaveBeenCalledTimes(1);
    const rows = [...document.querySelectorAll(".notice")];
    expect(rows.map((row) => [row.classList.contains("fresh"), row.disabled])).toEqual([[true, false], [true, true], [false, false]]);
    expect(rows[1].textContent).toContain("<b>Listo</b>");
    press(document.querySelector(".clear"));
    expect(onClear).toHaveBeenCalled();
    press(rows[2]);
    expect(onOpen).toHaveBeenCalledWith(NOTICES[2]);
    expect(document.querySelector(".notices-panel")).toBe(null);
  });
});
