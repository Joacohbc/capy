import { describe, expect, it } from "vitest";
import { assetOf, chosen, entryOf, pictureType, withAddresses } from "@/control/memoryView.js";

describe("memoryView", () => {
  it("makes an address of the name of an attachment, and the name back", () => {
    const text = withAddresses("![a](assets/a plan.pdf.svg) [Video: b](assets/b%20c.mp4) [d](https://x.y/a b)");
    expect(text).toBe("![a](assets/a%20plan.pdf.svg) [Video: b](assets/b%20c.mp4) [d](https://x.y/a b)");
    expect(assetOf("assets/a%20plan.pdf.svg")).toBe("a plan.pdf.svg");
    expect(assetOf("assets/100%.png")).toBe("100%.png");
    expect(assetOf("https://x.y/assets/a.png")).toBeNull();
    expect(withAddresses('![p](assets/a b.png "A title")')).toBe('![p](assets/a%20b.png "A title")');
    expect(withAddresses("![p](assets/100%.png)")).toBe("![p](assets/100%25.png)");
    expect([pictureType("A.PNG"), pictureType("a.mp4")]).toEqual(["image/png", null]);
  });

  it("knows what a file of the memory is", () => {
    expect(entryOf("/s/capy/space-memory/w1/memory/api.carpi")).toEqual({ kind: "topic", name: "api" });
    expect(entryOf("/s/capy/space-memory/w1/tasks/T3.json")).toEqual({ kind: "task", name: "T3" });
    expect(entryOf("/s/capy/space-memory/w1/README.md")).toBeNull();
  });

  it("keeps what is open while it exists, and else opens the first thing", () => {
    const contents = { topics: [], decisions: [{ name: "2" }, { name: "1" }], tasks: [], conversations: [] };
    expect(chosen(contents, { kind: "decision", name: "1" })).toEqual({ kind: "decision", name: "1" });
    expect(chosen(contents, { kind: "topic", name: "gone" })).toEqual({ kind: "decision", name: "2" });
    expect(chosen({ topics: [], decisions: [], tasks: [], conversations: [] }, null)).toBeNull();
  });
});
