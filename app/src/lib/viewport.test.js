import { describe, expect, it } from "vitest";
import { DESKTOP_VIEW, nextView } from "@/lib/viewport.js";

const start = { ...DESKTOP_VIEW, width: 0, tallest: 0 };
const phone = { width: 390, height: 844, visualHeight: 844, coarse: true, screenSide: 390, editing: true };

describe("nextView", () => {
  it("shrinks to what iOS leaves visible above the keyboard", () => {
    const closed = nextView(start, phone);
    expect(closed).toMatchObject({ height: 844, compact: true, touch: true, keyboard: false });
    const open = nextView(closed, { ...phone, visualHeight: 508.4 });
    expect(open).toMatchObject({ height: 508, keyboard: true });
    expect(nextView(open, phone)).toMatchObject({ height: 844, keyboard: false });
  });

  it("notices the keyboard on Android, where the whole page shrinks", () => {
    const open = nextView(nextView(start, phone), { ...phone, height: 500, visualHeight: 500 });
    expect(open).toMatchObject({ height: 500, keyboard: true });
  });

  it("keeps the layout still while pinched", () => {
    const closed = nextView(start, phone);
    expect(nextView(closed, { ...phone, visualHeight: 400, scale: 2 })).toBe(closed);
  });

  it("stays compact in landscape and does not take the rotation for a keyboard", () => {
    const rotated = nextView(nextView(start, phone), { ...phone, width: 844, height: 390, visualHeight: 390 });
    expect(rotated).toMatchObject({ compact: true, keyboard: false });
  });

  it("does not turn a tablet compact when its keyboard opens", () => {
    const tablet = { width: 1180, height: 820, visualHeight: 820, coarse: true, screenSide: 820, editing: true };
    expect(nextView(nextView(start, tablet), { ...tablet, visualHeight: 420 })).toMatchObject({ compact: false, keyboard: true });
  });

  it("keeps a tablet's layout when it rotates with the keyboard open", () => {
    const tablet = { width: 820, height: 1180, visualHeight: 700, coarse: true, screenSide: 820, editing: true };
    const rotated = nextView(nextView(start, tablet), { ...tablet, width: 1180, height: 820, visualHeight: 400 });
    expect(rotated).toMatchObject({ compact: false, keyboard: true });
  });

  it("does not take a split screen for a keyboard when nothing is being edited", () => {
    const split = nextView(nextView(start, phone), { ...phone, height: 420, visualHeight: 420, editing: false });
    expect(split).toMatchObject({ height: 420, keyboard: false });
  });

  it("leaves a wide desktop browser alone and works without visualViewport", () => {
    expect(nextView(start, { width: 1400, height: 400 })).toMatchObject({ compact: false, touch: false, keyboard: false, height: 400 });
  });
});
