import { describe, expect, it } from "vitest";
import { qrPath } from "@/lib/qr.js";

function drawQr(text) {
  const qr = qrPath(text);
  const dark = new Set();
  for (const match of qr.path.matchAll(/M(\d+) (\d+)h1v1h-1z/g)) dark.add(`${match[1]},${match[2]}`);
  const margin = 4;
  const scale = 4;
  const side = (qr.size + margin * 2) * scale;
  const data = new Uint8ClampedArray(side * side * 4).fill(255);
  for (let row = 0; row < qr.size; row++) {
    for (let col = 0; col < qr.size; col++) {
      if (!dark.has(`${col},${row}`)) continue;
      for (let y = 0; y < scale; y++) {
        for (let x = 0; x < scale; x++) {
          const at = (((row + margin) * scale + y) * side + (col + margin) * scale + x) * 4;
          data[at] = data[at + 1] = data[at + 2] = 0;
        }
      }
    }
  }
  return { width: side, height: side, data };
}

describe("qr decode", () => {
  it("reads a URL drawn from qrPath", async () => {
    const { decodeQR } = await import("qr/decode.js");
    const url = "https://capy.example.com/#otk=c0de";
    expect(decodeQR(drawQr(url))).toBe(url);
  });
});
