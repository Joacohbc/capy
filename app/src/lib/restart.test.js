import { describe, expect, it } from "vitest";
import { restartPlan } from "@/lib/restart.js";

const ready = { state: "ready", version: "2.0.0", protocolChanged: false };

describe("restartPlan", () => {
  it("restarts at once without an update, and keeps the terminals", () => {
    for (const update of [null, { state: "available", version: "2.0.0", protocolChanged: false }, ready]) {
      expect(restartPlan(update, [])).toEqual({ stopDaemon: false, save: null, confirm: null });
    }
  });

  it("asks to save first, and names the version only if it changes", () => {
    expect(restartPlan(null, ["a.js", "b.js"]).save.detail).toBe("a.js, b.js. Se guardan antes de reiniciar.");
    expect(restartPlan(ready, ["a.js"]).save.detail).toContain("v2.0.0");
  });

  it("asks before it closes the terminals", () => {
    const plan = restartPlan({ ...ready, protocolChanged: true }, []);
    expect(plan.stopDaemon).toBe(true);
    expect(plan.confirm.detail).toContain("se cierran las terminales");
  });

  it("waits for an update that is being installed", () => {
    expect(restartPlan({ state: "installing", version: "2.0.0" }, []).refusal).toBeTruthy();
  });
});
