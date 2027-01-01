/** What the bell shows of the last notices (D76). What was seen is of each device. */

const SEEN = "capy.notices.seen";

/** How many came after the one that was seen last. With nothing seen yet, all are new. */
export function unseenNotices(notices, seen) {
  const at = notices.findIndex((notice) => notice.id === seen);
  return at === -1 ? notices.length : at;
}

export function readSeen(storage = globalThis.localStorage) {
  try {
    return storage.getItem(SEEN);
  } catch {
    return null;
  }
}

export function saveSeen(id, storage = globalThis.localStorage) {
  try {
    storage.setItem(SEEN, id);
  } catch {}
}

/** `{ space, tab }` with names, for the ones that are still open; null if the tab was closed. */
export function placeOf(ws, notice, labelFor) {
  const space = ws?.spaces.find((one) => one.tabs.some((tab) => tab.id === notice.tab));
  return space ? { space: space.name, tab: labelFor(space.tabs.find((tab) => tab.id === notice.tab)) } : null;
}

/** The notice in the address that a notification opened, which is taken out of it. */
export function takeNoticeFromUrl(where = globalThis) {
  const url = new URL(where.location.href);
  const id = url.searchParams.get("notice");
  if (!id) return null;
  url.searchParams.delete("notice");
  where.history.replaceState(where.history.state, "", url);
  return id;
}
