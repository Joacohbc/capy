// What the page says while capy-web does not answer (D76): nothing for a short cut, then that it tries
// again, and if Cloudflare Access ended its session, that the user has to sign in.

/** A change of network takes less: it must not blink. */
export const SHOW_AFTER_MS = 1500;
/** Failed attempts before it asks whether a sign-in is in front. */
const CHECK_AFTER = 3;
const CHECK_EVERY_MS = 30_000;

/** Whether something in front of capy-web (Cloudflare Access) answers with a redirect to its sign-in. */
export async function isSignedOut(get = fetch) {
  try {
    return (await get("/", { redirect: "manual", cache: "no-store", signal: AbortSignal.timeout(8000) })).type === "opaqueredirect";
  } catch {
    return false;
  }
}

/** `onChange` gets null (all well), "lost", "offline", "signed-out" or "stale". */
export function createConnection({ onChange, isOnline = () => navigator.onLine, checkSignedOut = isSignedOut, now = Date.now }) {
  let state = null;
  let round = 0;
  let isLost = false;
  let timer = null;
  let isOut = false;
  let checkedAt = -Infinity;

  function tell(next) {
    if (next !== state) onChange((state = next));
  }
  const show = () => tell(isOut ? "signed-out" : isOnline() ? "lost" : "offline");

  function back() {
    clearTimeout(timer);
    timer = null;
    round++;
    [isLost, isOut, checkedAt] = [false, false, -Infinity];
    tell(null);
  }

  /** Each time that it closes or cannot connect; `failures`, in a row. */
  async function lost(failures) {
    isLost = true;
    if (state && state !== "stale") show();
    else timer ??= setTimeout(show, SHOW_AFTER_MS);
    if (failures < CHECK_AFTER || !isOnline() || now() - checkedAt < CHECK_EVERY_MS) return;
    checkedAt = now();
    const mine = round;
    const answer = await checkSignedOut();
    if (mine !== round) return;
    isOut = answer;
    if (state) show();
  }

  /** Connected, but with a capy-web that started again, and the page cannot load again by itself. */
  function stale() {
    if (isLost) return;
    back();
    tell("stale");
  }

  return { back, stale, lost, refresh: () => state && state !== "stale" && show() };
}
