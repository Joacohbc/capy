import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SCAN_EVERY_MS, createScanner } from "@/lib/qrScan.js";

let track;
let stream;

beforeEach(() => {
  vi.useFakeTimers();
  track = { stop: vi.fn() };
  stream = { getTracks: () => [track] };
});

afterEach(() => {
  vi.useRealTimers();
});

async function begin(scanner) {
  let started;
  try {
    started = Promise.resolve(scanner.start()).catch(() => {});
  } catch {
    started = Promise.resolve();
  }
  await vi.advanceTimersByTimeAsync(0);
  await started;
}

describe("scanning QR codes", () => {
  it("finds the text after a picture without a QR and turns the camera off", async () => {
    let picture = 0;
    const onText = vi.fn(() => true);
    const onError = vi.fn();
    const decode = vi.fn(() => {
      if (picture === 1) throw new Error("no QR");
      return "https://capy.example.com/#otk=abc123";
    });
    const scanner = createScanner({
      video: {},
      getCamera: async () => stream,
      grab: () => ({ n: ++picture }),
      decode,
      onText,
      onError,
    });

    await begin(scanner);
    await vi.advanceTimersByTimeAsync(SCAN_EVERY_MS * 2);

    expect(onText).toHaveBeenCalledTimes(1);
    expect(onText).toHaveBeenCalledWith("https://capy.example.com/#otk=abc123");
    expect(track.stop).toHaveBeenCalled();
  });

  it("keeps going when the text is not good and does not repeat the same text", async () => {
    let text = "first";
    const onText = vi.fn(() => false);
    const scanner = createScanner({
      video: {},
      getCamera: async () => stream,
      grab: () => ({}),
      decode: () => text,
      onText,
      onError: vi.fn(),
    });

    await begin(scanner);
    await vi.advanceTimersByTimeAsync(SCAN_EVERY_MS * 3);

    expect(onText).toHaveBeenCalledTimes(1);
    expect(onText).toHaveBeenCalledWith("first");
    expect(track.stop).not.toHaveBeenCalled();

    text = "second";
    await vi.advanceTimersByTimeAsync(SCAN_EVERY_MS * 2);

    expect(onText).toHaveBeenCalledTimes(2);
    expect(onText).toHaveBeenLastCalledWith("second");
    expect(track.stop).not.toHaveBeenCalled();

    scanner.stop();
  });

  it("rests between pictures also when reading one takes longer", async () => {
    const decode = vi.fn(() => {
      vi.setSystemTime(Date.now() + SCAN_EVERY_MS * 5);
      throw new Error("no QR");
    });
    const scanner = createScanner({ video: {}, getCamera: async () => stream, grab: () => ({}), decode, onText: vi.fn(), onError: vi.fn() });
    await begin(scanner);
    await vi.advanceTimersByTimeAsync(SCAN_EVERY_MS);
    expect(decode).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount(), "the next one is asked for only after this one").toBe(1);
    scanner.stop();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("stops the stream and decodes nothing when stopped while waiting for the camera", async () => {
    let give;
    const camera = new Promise((resolve) => {
      give = resolve;
    });
    const decode = vi.fn(() => "text");
    const onText = vi.fn(() => true);
    const scanner = createScanner({
      video: {},
      getCamera: () => camera,
      grab: () => ({}),
      decode,
      onText,
      onError: vi.fn(),
    });

    let starting;
    try {
      starting = Promise.resolve(scanner.start()).catch(() => {});
    } catch {
      starting = Promise.resolve();
    }
    scanner.stop();
    give(stream);
    await vi.advanceTimersByTimeAsync(0);
    await starting;
    await vi.advanceTimersByTimeAsync(SCAN_EVERY_MS * 3);

    expect(track.stop).toHaveBeenCalled();
    expect(decode).not.toHaveBeenCalled();
    expect(onText).not.toHaveBeenCalled();
  });

  it("reports a camera error and leaves no timer alive", async () => {
    const failure = new Error("no camera");
    const onError = vi.fn();
    const scanner = createScanner({
      video: {},
      getCamera: async () => {
        throw failure;
      },
      grab: () => ({}),
      decode: () => "text",
      onText: vi.fn(() => true),
      onError,
    });

    await begin(scanner);

    expect(onError).toHaveBeenCalledWith(failure);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("can be stopped twice without an error", async () => {
    const scanner = createScanner({
      video: {},
      getCamera: async () => stream,
      grab: () => ({}),
      decode: () => "text",
      onText: vi.fn(() => true),
      onError: vi.fn(),
    });

    await begin(scanner);
    scanner.stop();
    expect(() => scanner.stop()).not.toThrow();
    expect(track.stop).toHaveBeenCalled();
  });
});
