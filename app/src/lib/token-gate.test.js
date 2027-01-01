// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ decode: vi.fn(), retry: vi.fn() }));

vi.mock("qr/decode.js", () => ({ decodeQR: (...args) => mocks.decode(...args) }));
vi.mock("@/lib/web-transport.js", () => ({
  createWebTransport: () => ({ connect: () => {}, retry: mocks.retry, invoke: async () => null, listen: () => async () => {}, wake: () => {}, rest: () => {} }),
  WebChannel: class {},
  WEB_PROTOCOL_VERSION: 1,
}));

import { onDenied, showNotice } from "@/lib/ipc.js";

let track;
let getUserMedia;

beforeEach(() => {
  mocks.decode.mockReset().mockReturnValue(`${location.origin}/#otk=abc`);
  mocks.retry.mockReset();
  track = { stop: vi.fn() };
  const stream = { getTracks: () => [track] };
  getUserMedia = vi.fn(async () => stream);
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia } });
  Object.defineProperty(HTMLVideoElement.prototype, "videoWidth", { configurable: true, get: () => 200 });
  Object.defineProperty(HTMLVideoElement.prototype, "videoHeight", { configurable: true, get: () => 200 });
  HTMLMediaElement.prototype.play = vi.fn(async () => {});
  HTMLCanvasElement.prototype.getContext = vi.fn(() => ({
    drawImage: vi.fn(),
    getImageData: () => ({ width: 200, height: 200, data: new Uint8ClampedArray(200 * 200 * 4) }),
  }));
});

afterEach(() => {
  showNotice("", "", () => {});
  document.body.replaceChildren();
  vi.restoreAllMocks();
});

describe("token gate camera", () => {
  it("reads a QR of this address, stops the camera and retries", async () => {
    onDenied("token");
    const scan = [...document.querySelectorAll("button")].find((b) => b.textContent === "Escanear QR");
    expect(scan).toBeTruthy();
    scan.click();
    await vi.waitFor(() => expect(mocks.decode).toHaveBeenCalled());
    await vi.waitFor(() => expect(mocks.retry).toHaveBeenCalled());
    expect(track.stop).toHaveBeenCalled();
    expect(document.querySelector(".qr-scan")).toBeNull();
  });

  it("keeps scanning and sends nothing for another address", async () => {
    mocks.decode.mockReturnValue("https://other.example.com/#otk=abc");
    onDenied("token");
    [...document.querySelectorAll("button")].find((b) => b.textContent === "Escanear QR").click();
    await vi.waitFor(() => expect(document.querySelector(".token-gate-error").textContent).toContain("other.example.com"));
    expect(mocks.retry).not.toHaveBeenCalled();
    expect(track.stop).not.toHaveBeenCalled();
  });

  it("stops the camera when the gate is replaced", async () => {
    mocks.decode.mockReturnValue("");
    onDenied("token");
    [...document.querySelectorAll("button")].find((b) => b.textContent === "Escanear QR").click();
    await vi.waitFor(() => expect(mocks.decode).toHaveBeenCalled());
    onDenied("token");
    expect(track.stop).toHaveBeenCalled();
    expect(document.querySelector(".qr-scan")).toBeNull();
  });

  it("gives the focus back to its button when the scan is cancelled", () => {
    onDenied("token");
    const button = (text) => [...document.querySelectorAll("button")].find((b) => b.textContent === text);
    button("Escanear QR").click();
    expect(document.activeElement).toBe(button("Escanear QR"));
    button("Cancelar").focus();
    button("Cancelar").click();
    expect(document.querySelector(".qr-scan")).toBeNull();
    expect(document.activeElement).toBe(button("Escanear QR"));
  });

  it("takes a one-time link, the way back for a revoked browser without a camera", () => {
    onDenied("revoked");
    const [input, form, error] = ["input", "form", ".token-gate-error"].map((one) => document.querySelector(one));
    expect(form.textContent).toContain("enlace de un solo uso");
    input.value = `${location.origin}/#otk=abc123`;
    form.dispatchEvent(new Event("submit", { cancelable: true }));
    expect(mocks.retry).toHaveBeenCalledOnce();
    expect(error.textContent).toBe("Conectando…");
  });

  it("hides the scan button without a camera API", () => {
    Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: undefined });
    onDenied("token");
    expect([...document.querySelectorAll("button")].some((b) => b.textContent === "Escanear QR")).toBe(false);
  });
});
