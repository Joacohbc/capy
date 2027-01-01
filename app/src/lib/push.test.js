import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke }));

import { disablePush, enablePush, isToldByPush, onNoticePressed, pushObstacle, renewPush } from "@/lib/push.js";

const KEY = "BAEC";
const KEY_BYTES = Uint8Array.from([4, 1, 2]);
let where, current, permission, devices;

function subscriptionOf(key, endpoint) {
  const made = {
    options: { applicationServerKey: key.buffer },
    toJSON: () => ({ endpoint, keys: { p256dh: "p", auth: "a" } }),
    unsubscribe: vi.fn(async () => void (current = null)),
  };
  return made;
}

beforeEach(() => {
  [current, permission, devices] = [null, "granted", []];
  const pushManager = {
    getSubscription: async () => current,
    subscribe: vi.fn(async ({ applicationServerKey }) => (current = subscriptionOf(applicationServerKey, "https://push/new"))),
  };
  const registration = { pushManager };
  const worker = new EventTarget();
  where = {
    isSecureContext: true,
    PushManager: class {},
    Notification: { get permission() { return permission; }, requestPermission: vi.fn(async () => permission) },
    navigator: { userAgent: "Android", maxTouchPoints: 5, serviceWorker: Object.assign(worker, { ready: Promise.resolve(registration), getRegistration: async () => registration }) },
  };
  mocks.invoke.mockReset().mockImplementation(async (command) => (command === "web_push_key" ? KEY : command === "web_devices_list" ? devices : null));
});

const told = () => mocks.invoke.mock.calls.filter(([command]) => command === "web_push_subscribe").map(([, { subscription }]) => subscription);

describe("notices on a phone", () => {
  it("says why a browser cannot have them", () => {
    expect(pushObstacle(where)).toBe(null);
    expect(pushObstacle({ ...where, isSecureContext: false })).toContain("HTTPS");
    expect(pushObstacle({ ...where, PushManager: undefined })).toContain("no permite");
    expect(pushObstacle({ ...where, PushManager: undefined, navigator: { ...where.navigator, serviceWorker: {}, maxTouchPoints: 5, userAgent: "iPhone" } })).toContain("pantalla de inicio");
    permission = "denied";
    expect(pushObstacle(where)).toContain("bloqueadas");
  });

  it("subscribes with the key of capy and tells where", async () => {
    await enablePush({ agents: true }, where);
    expect([...new Uint8Array(current.options.applicationServerKey)]).toEqual([...KEY_BYTES]);
    expect(told()).toEqual([{ endpoint: "https://push/new", p256dh: "p", auth: "a", agents: true }]);
    expect(isToldByPush()).toBe(true);
    await disablePush(where);
    expect(told().at(-1)).toBe(null);
    expect([current, isToldByPush()]).toEqual([null, false]);
  });

  it("stays off when the user turns it off while it is being renewed", async () => {
    devices = [{ isThis: true, notices: true, agentNotices: false }];
    const capy = mocks.invoke.getMockImplementation();
    mocks.invoke.mockImplementation(async (command, args) => {
      const answer = await capy(command, args);
      if (command === "web_push_key") await new Promise((resolve) => setTimeout(resolve, 20));
      return answer;
    });
    await Promise.all([renewPush(where), disablePush(where)]);
    expect(told().at(-1)).toBe(null);
    expect([current, isToldByPush()]).toEqual([null, false]);
  });

  it("does what waits behind a change that failed", async () => {
    mocks.invoke.mockRejectedValueOnce(new Error("offline"));
    const [renewed, disabled] = await Promise.allSettled([renewPush(where), disablePush(where)]);
    expect([renewed.status, disabled.status]).toEqual(["rejected", "fulfilled"]);
    expect(told()).toEqual([null]);
  });

  it("asks nothing of capy without permission, or without the worker", async () => {
    permission = "default";
    await expect(enablePush({}, where)).rejects.toThrow("permiso");
    permission = "granted";
    where.navigator.serviceWorker.getRegistration = async () => undefined;
    await expect(enablePush({}, where)).rejects.toThrow("recarga");
    expect(told()).toEqual([]);
  });

  it("changes a subscription that another capy made at this address", async () => {
    const old = (current = subscriptionOf(Uint8Array.from([4, 9, 9]), "https://push/old"));
    await enablePush({}, where);
    expect(old.unsubscribe).toHaveBeenCalled();
    expect(told()[0].endpoint).toBe("https://push/new");
  });

  it("tells it again when the app starts, only if this device wanted it", async () => {
    current = subscriptionOf(KEY_BYTES, "https://push/moved");
    devices = [{ isThis: true, notices: false }, { isThis: false, notices: true }];
    await renewPush(where);
    expect(told()).toEqual([]);
    devices = [{ isThis: true, notices: true, agentNotices: false }];
    await renewPush(where);
    expect(told()).toEqual([{ endpoint: "https://push/moved", p256dh: "p", auth: "a", agents: false }]);
  });

  it("forgets the subscription when the user took the permission away", async () => {
    devices = [{ isThis: true, notices: true, agentNotices: true }];
    await renewPush(where);
    expect(isToldByPush()).toBe(true);
    permission = "denied";
    await renewPush(where);
    expect([told().at(-1), isToldByPush(), current]).toEqual([null, false, null]);
  });

  it("is turned off also without the worker", async () => {
    where.navigator.serviceWorker.getRegistration = async () => undefined;
    await disablePush(where);
    expect(told()).toEqual([null]);
  });

  it("does not say that capy tells it when it could not be renewed", async () => {
    await disablePush(where);
    devices = [{ isThis: true, notices: true, agentNotices: true }];
    Object.defineProperty(where.navigator.serviceWorker, "ready", { value: new Promise(() => {}), configurable: true });
    vi.useFakeTimers();
    const renewed = expect(renewPush(where)).rejects.toThrow("recarga");
    await vi.advanceTimersByTimeAsync(5000);
    await renewed;
    vi.useRealTimers();
    expect(isToldByPush()).toBe(false);
  });

  it("hears the notice that was pressed", () => {
    const heard = vi.fn();
    const stop = onNoticePressed(heard, where);
    const say = (data) => where.navigator.serviceWorker.dispatchEvent(Object.assign(new Event("message"), { data }));
    say({ type: "other" });
    say({ type: "notice", id: "n1" });
    stop();
    say({ type: "notice", id: "n2" });
    expect(heard.mock.calls).toEqual([["n1"]]);
  });
});
