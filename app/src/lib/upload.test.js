import { describe, expect, it, vi } from "vitest";
import { attachAsked, MAX_UPLOAD_BYTES, pastedImageName, pathsLine, uploadAll, uploadFile } from "@/lib/upload.js";

describe("attachAsked", () => {
  it("opens the picker only on a new request, not when a panel mounts with an old one", () => {
    expect(attachAsked(3, 3)).toBe(false);
    expect(attachAsked(3, 4)).toBe(true);
  });
});

describe("upload", () => {
  it("names clipboard images by their type", () => {
    expect(pastedImageName("image/jpeg", 5)).toBe("paste-5.jpg");
    expect(pastedImageName("image/x-unknown", 5)).toBe("paste-5.png");
  });

  it("types paths a shell keeps whole", () => {
    expect(pathsLine(["/tmp/capy-prompts/upload-1/assets/a.png", "/tmp/x y/it's.pdf"])).toBe("/tmp/capy-prompts/upload-1/assets/a.png '/tmp/x y/it'\\''s.pdf'");
  });

  it("posts the raw bytes and returns the path", async () => {
    const fetcher = vi.fn(async () => ({ ok: true, json: async () => ({ path: "/tmp/capy-prompts/upload-1/assets/a.png" }) }));
    const blob = new Blob(["x"]);
    expect(await uploadFile(blob, "a b.png", "/capy-upload/k", fetcher)).toBe("/tmp/capy-prompts/upload-1/assets/a.png");
    expect(fetcher).toHaveBeenCalledWith("/capy-upload/k?name=a%20b.png", { method: "POST", body: blob });
  });

  it("refuses oversized files before sending and reports server errors", async () => {
    const fetcher = vi.fn();
    const big = { size: MAX_UPLOAD_BYTES + 1 };
    await expect(uploadFile(big, "big.bin", "/capy-upload/k", fetcher)).rejects.toThrow(/big\.bin/);
    expect(fetcher).not.toHaveBeenCalled();
    const failing = async () => ({ ok: false, text: async () => "el archivo está vacío", statusText: "Bad Request" });
    await expect(uploadFile(new Blob([]), "e.txt", "/capy-upload/k", failing)).rejects.toThrow("el archivo está vacío");
    await expect(uploadFile(new Blob(["x"]), "a", null)).rejects.toThrow();
  });

  it("uploads several in order and names unnamed clipboard images", async () => {
    const seen = [];
    const paths = await uploadAll([{ name: "a.pdf", type: "application/pdf" }, { name: "", type: "image/png" }], async (_, name) => {
      seen.push(name);
      return `/p/${name}`;
    });
    expect(seen[0]).toBe("a.pdf");
    expect(seen[1]).toMatch(/^paste-\d+\.png$/);
    expect(paths).toHaveLength(2);
  });
});
