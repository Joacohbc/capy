import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createConnection, isSignedOut, SHOW_AFTER_MS } from "@/lib/connection.js";

describe("the connection of the page", () => {
  let said, online, out, time, connection;
  beforeEach(() => {
    vi.useFakeTimers();
    [said, online, out, time] = [[], true, false, 0];
    connection = createConnection({ onChange: (state) => said.push(state), isOnline: () => online, checkSignedOut: vi.fn(async () => out), now: () => time });
  });
  afterEach(() => vi.useRealTimers());

  it("says nothing of a short cut", () => {
    connection.lost(0);
    vi.advanceTimersByTime(SHOW_AFTER_MS - 1);
    connection.back();
    vi.advanceTimersByTime(SHOW_AFTER_MS * 2);
    expect(said).toEqual([]);
  });

  it("says that it is lost once, whatever it fails, and when it is back", () => {
    connection.lost(0);
    connection.lost(1);
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    connection.lost(2);
    connection.back();
    expect(said).toEqual(["lost", null]);
  });

  it("tells a device without network, and when it has it again", () => {
    online = false;
    connection.lost(0);
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    online = true;
    connection.refresh();
    expect(said).toEqual(["offline", "lost"]);
  });

  it("asks for the sign-in only after some failures, and not each time", async () => {
    const check = vi.fn(async () => true);
    connection = createConnection({ onChange: (state) => said.push(state), isOnline: () => true, checkSignedOut: check, now: () => time });
    await connection.lost(0);
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    await connection.lost(2);
    expect(check).not.toHaveBeenCalled();
    await connection.lost(3);
    await connection.lost(4);
    expect(check).toHaveBeenCalledOnce();
    expect(said).toEqual(["lost", "signed-out"]);
    time = 31_000;
    await connection.lost(5);
    expect(check).toHaveBeenCalledTimes(2);
  });

  it("forgets an answer that comes when it is already back", async () => {
    let answer;
    connection = createConnection({ onChange: (state) => said.push(state), isOnline: () => true, checkSignedOut: () => new Promise((resolve) => (answer = resolve)), now: () => time });
    const asked = connection.lost(3);
    connection.back();
    answer(true);
    await asked;
    connection.lost(0);
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    expect(said).toEqual(["lost"]);
  });

  it("forgets it also when it was lost again meanwhile", async () => {
    const answers = [];
    connection = createConnection({ onChange: (state) => said.push(state), isOnline: () => true, checkSignedOut: () => new Promise((resolve) => answers.push(resolve)), now: () => time });
    const asked = connection.lost(3);
    connection.back();
    connection.lost(0);
    answers[0](true);
    await asked;
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    expect(said).toEqual(["lost"]);
  });

  it("does not say it of a connection that was cut meanwhile", () => {
    connection.lost(0);
    connection.stale();
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    expect(said).toEqual(["lost"]);
  });

  it("goes on telling that the page is of before, until it is lost again", () => {
    connection.stale();
    connection.refresh();
    expect(said).toEqual(["stale"]);
    connection.lost(0);
    vi.advanceTimersByTime(SHOW_AFTER_MS);
    expect(said).toEqual(["stale", "lost"]);
  });

  it("knows the redirect of a sign-in from an error and from capy", async () => {
    expect(await isSignedOut(async () => ({ type: "opaqueredirect" }))).toBe(true);
    expect(await isSignedOut(async () => ({ type: "basic", ok: true }))).toBe(false);
    expect(await isSignedOut(async () => { throw new TypeError("network"); })).toBe(false);
  });
});
