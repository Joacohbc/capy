import { describe, expect, it } from "vitest";
import { createStatusHub } from "@/remote/status.js";

describe("ssh status hub", () => {
  it("wakes only the panels of the host that connected, on every reconnect", () => {
    const hub = createStatusHub();
    const calls = [];
    const stop = hub.onConnected("rbpi", () => calls.push("rbpi"));
    hub.onConnected("prod", () => calls.push("prod"));
    hub.dispatch({ host: "rbpi", status: "connecting" });
    hub.dispatch({ host: "rbpi", status: "connected" });
    hub.dispatch({ host: "rbpi", status: "reconnecting" });
    hub.dispatch({ host: "rbpi", status: "connected" });
    expect(calls).toEqual(["rbpi", "rbpi"]);
    stop();
    hub.dispatch({ host: "rbpi", status: "connected" });
    expect(calls).toEqual(["rbpi", "rbpi"]);
  });

  it("reports every status and ignores local or malformed payloads", () => {
    const hub = createStatusHub();
    const seen = [];
    hub.onStatus((host, status, message) => seen.push([host, status, message]));
    expect(hub.onConnected(null, () => seen.push("never"))).toBeTypeOf("function");
    hub.dispatch(null);
    hub.dispatch({ status: "connected" });
    hub.dispatch({ host: "rbpi", status: "auth_error", message: "Permission denied" });
    expect(seen).toEqual([["rbpi", "auth_error", "Permission denied"]]);
  });
});
