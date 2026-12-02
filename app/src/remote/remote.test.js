import { describe, expect, it } from "vitest";
import { cleanSshHost, MAX_RECENT_REMOTES, recordRecentRemote, sessionKey } from "@/remote/remote.js";

describe("remote SSH helpers", () => {
  it("accepts valid hosts and rejects option injection or unsafe characters", () => {
    expect(cleanSshHost("prod")).toBe("prod");
    expect(cleanSshHost(" ubuntu@10.0.0.5:2222 ")).toBe("ubuntu@10.0.0.5:2222");
    expect(cleanSshHost("dev@[::1]:22")).toBe("dev@[::1]:22");

    for (const bad of ["", "   ", "-oProxyCommand=sh", "host with space", "a;id", "a/b", "a".repeat(257), null, 42]) {
      expect(cleanSshHost(bad)).toBeNull();
    }
  });

  it("produces collision-free composite session keys across daemons", () => {
    expect(sessionKey(null, 1)).toBe("local:1");
    expect(sessionKey("prod", 1)).toBe("prod:1");
    expect(sessionKey("staging", 1)).toBe("staging:1");
    expect(sessionKey(null, 1)).not.toBe(sessionKey("prod", 1));
  });

  it("records recent remotes deduplicated by host and capped", () => {
    let list = [];
    for (let i = 0; i < MAX_RECENT_REMOTES + 5; i++) {
      list = recordRecentRemote(list, { host: `host-${i}`, cwd: `/srv/${i}` });
    }
    expect(list).toHaveLength(MAX_RECENT_REMOTES);
    expect(list[0]).toEqual({ host: `host-${MAX_RECENT_REMOTES + 4}`, cwd: `/srv/${MAX_RECENT_REMOTES + 4}` });
    list = recordRecentRemote(list, { host: "host-10", cwd: "/updated" });
    expect(list[0]).toEqual({ host: "host-10", cwd: "/updated" });
    expect(list.filter((r) => r.host === "host-10")).toHaveLength(1);
  });
});
