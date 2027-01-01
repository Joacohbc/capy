// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import { setLang } from "@/lib/i18n.js";
import AgentsView from "@/agents/AgentsView.svelte";

let shown = null;
afterEach(() => {
  unmount(shown);
  document.body.replaceChildren();
});

it("opens the boards of an agent without going to its terminal", () => {
  setLang("es");
  const [onSelect, onBoards] = [vi.fn(), vi.fn()];
  const agent = (sessionId, host = null) => ({ sessionId, host, agent: "claude", state: "idle", space: "capy", label: `t${sessionId}`, cwd: "/" });
  const entries = [agent(1), agent(2), agent(3, "prod")];
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(AgentsView, { target, props: { entries, onSelect, onBoards, hasBoards: (entry) => entry.sessionId !== 2 } });
  flushSync();
  const buttons = target.querySelectorAll('button[aria-label="Ver sus tableros"]');
  expect(buttons).toHaveLength(1);
  buttons[0].click();
  expect(onBoards).toHaveBeenCalledWith(entries[0]);
  expect(onSelect).not.toHaveBeenCalled();
});
