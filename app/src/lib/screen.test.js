import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { watchScreen } from "@/lib/screen.js";

function fakeWhere({ width = 390, height = 800, scale = 3, touch = true, visible = true } = {}) {
  const listeners = new Map();
  const on = (target) => ({
    add: (type, fn) => listeners.set(`${target}:${type}`, fn),
    remove: (type, fn) => {
      if (listeners.get(`${target}:${type}`) === fn) listeners.delete(`${target}:${type}`);
    },
  });
  const win = on("window");
  const doc = on("document");
  const where = {
    innerWidth: width,
    innerHeight: height,
    devicePixelRatio: scale,
    document: {
      visibilityState: visible ? "visible" : "hidden",
      addEventListener: doc.add,
      removeEventListener: doc.remove,
    },
    matchMedia: () => ({ matches: touch }),
    addEventListener: win.add,
    removeEventListener: win.remove,
  };
  return {
    where,
    resize: (next) => {
      if (next.width !== undefined) where.innerWidth = next.width;
      if (next.height !== undefined) where.innerHeight = next.height;
      listeners.get("window:resize")?.();
    },
    visibility: (state) => {
      where.document.visibilityState = state;
      listeners.get("document:visibilitychange")?.();
    },
    listenerCount: () => listeners.size,
  };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("watchScreen", () => {
  it("tells the screen at once with rounded numbers inside the limits", () => {
    const tell = vi.fn();
    const fake = fakeWhere({ width: 390.4, height: 0, scale: 3.14159, touch: true, visible: true });
    watchScreen(tell, fake.where);
    expect(tell).toHaveBeenCalledTimes(1);
    expect(tell).toHaveBeenLastCalledWith({ width: 390, height: 1, scale: 3.14, touch: true, visible: true, page: expect.any(String) });

    const big = fakeWhere({ width: 99_999, scale: 99, touch: false });
    watchScreen(tell, big.where);
    expect(tell).toHaveBeenLastCalledWith({ width: 20_000, height: 800, scale: 10, touch: false, visible: true, page: expect.any(String) });
  });

  it("sends at most one change each second, with the last value, never the same twice", () => {
    const tell = vi.fn();
    const fake = fakeWhere({ width: 390 });
    const stop = watchScreen(tell, fake.where);
    tell.mockClear();

    fake.resize({ width: 400 });
    fake.resize({ width: 420 });
    expect(tell).not.toHaveBeenCalled();
    vi.advanceTimersByTime(999);
    expect(tell).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(tell).toHaveBeenCalledTimes(1);
    expect(tell).toHaveBeenLastCalledWith(expect.objectContaining({ width: 420 }));

    fake.resize({ width: 420 });
    vi.advanceTimersByTime(1000);
    expect(tell).toHaveBeenCalledTimes(1);

    fake.resize({ width: 430 });
    expect(tell).toHaveBeenCalledTimes(2);
    expect(tell).toHaveBeenLastCalledWith(expect.objectContaining({ width: 430 }));
    stop();
  });

  it("tells hidden at once and stops listening", () => {
    const tell = vi.fn();
    const fake = fakeWhere();
    const stop = watchScreen(tell, fake.where);
    tell.mockClear();

    fake.resize({ width: 500 });
    fake.visibility("hidden");
    expect(tell).toHaveBeenCalledTimes(1);
    expect(tell).toHaveBeenLastCalledWith(expect.objectContaining({ width: 500, visible: false }));
    vi.advanceTimersByTime(2000);
    expect(tell).toHaveBeenCalledTimes(1);
    expect(fake.listenerCount()).toBe(2);

    stop();
    expect(fake.listenerCount()).toBe(0);
    fake.resize({ width: 600 });
    expect(tell).toHaveBeenCalledTimes(1);
  });

  it("waits with the changes of a hidden page, and says which page it is", () => {
    const tell = vi.fn();
    const fake = fakeWhere({ visible: false });
    watchScreen(tell, fake.where);
    for (const width of [500, 600, 700]) fake.resize({ width });
    expect(tell).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1000);
    expect(tell).toHaveBeenCalledTimes(2);
    expect(tell.mock.calls[1][0].width).toBe(700);
    expect(tell.mock.calls[1][0].page).toBe(tell.mock.calls[0][0].page);
    watchScreen(tell, fakeWhere().where);
    expect(tell.mock.calls[2][0].page).not.toBe(tell.mock.calls[0][0].page);
  });
});
