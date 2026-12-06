import { describe, expect, it } from "vitest";
import { MENU_MARGIN_PX, placeContextMenu } from "@/lib/menuPosition.js";

describe("placeContextMenu", () => {
  const viewport = { width: 1200, height: 800 };
  const size = { width: 200, height: 240 };

  it("opens downward when there is enough room below the anchor", () => {
    expect(placeContextMenu({ x: 100, y: 120 }, size, viewport)).toEqual({
      left: 100,
      top: 120,
    });
  });

  it("flips upward when opening downward would clip the bottom edge", () => {
    expect(placeContextMenu({ x: 100, y: 740 }, size, viewport)).toEqual({
      left: 100,
      top: 500,
    });
  });

  it("clamps inside the viewport when the menu cannot fit above or below", () => {
    const shortViewport = { width: 1200, height: 300 };
    expect(placeContextMenu({ x: 100, y: 150 }, size, shortViewport)).toEqual({
      left: 100,
      top: 300 - 240 - MENU_MARGIN_PX,
    });
  });

  it("clamps horizontally when anchored near the right or left edge", () => {
    expect(placeContextMenu({ x: 1150, y: 100 }, size, viewport)).toEqual({
      left: 1200 - 200 - MENU_MARGIN_PX,
      top: 100,
    });
    expect(placeContextMenu({ x: -10, y: 100 }, size, viewport)).toEqual({
      left: MENU_MARGIN_PX,
      top: 100,
    });
  });
});
