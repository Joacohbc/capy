// What a browser enters with (D75): a token of its own, which capy-web gives once, or to get it, the
// token of the run (`#token=…`) or a one-time code (`#otk=…`). Kept in the localStorage of this origin.

const RUN_KEY = "capy-web-token";
const DEVICE_KEY = "capy-web-device";

const BROWSERS = [[/Edg(e|A|iOS)?\//, "Edge"], [/OPR\//, "Opera"], [/SamsungBrowser\//, "Samsung Internet"], [/(Firefox|FxiOS)\//, "Firefox"], [/(Chrome|CriOS)\//, "Chrome"], [/Safari\//, "Safari"]];
const SYSTEMS = [[/Android/, "Android"], [/iPhone/, "iPhone"], [/iPad/, "iPad"], [/Windows/, "Windows"], [/CrOS/, "ChromeOS"], [/Mac OS X/, "macOS"], [/Linux/, "Linux"]];

/** «Chrome · Android», for the user to know it in the list. */
export function deviceName(userAgent) {
  const nameIn = (list) => list.find(([pattern]) => pattern.test(userAgent ?? ""))?.[1];
  return [nameIn(BROWSERS), nameIn(SYSTEMS)].filter(Boolean).join(" · ");
}

/** A storage that is full or blocked lasts as long as the page. */
function safeStorage(find) {
  const memory = new Map();
  const attempt = (action) => {
    try {
      return action(find());
    } catch {
      return undefined;
    }
  };
  return {
    get: (key) => memory.get(key) ?? attempt((storage) => storage?.getItem(key)) ?? null,
    set(key, value) {
      memory.delete(key);
      attempt((storage) => storage?.setItem(key, value));
      if (attempt((storage) => storage?.getItem(key)) !== value) memory.set(key, value);
    },
    remove(key) {
      memory.delete(key);
      attempt((storage) => storage?.removeItem(key));
      if (attempt((storage) => storage?.getItem(key))) memory.set(key, "");
    },
  };
}

/** `storage` is a function: only reading `localStorage` can already fail. */
export function createWebLogin({ storage: find, userAgent }) {
  const storage = safeStorage(find);
  let code = null;
  let sent = {};

  /** Keeps what the address brings. Whether there was something, which has to leave the address. */
  function readHash(hash) {
    const params = new URLSearchParams((hash ?? "").replace(/^#/, ""));
    const [token, otk] = [params.get("token"), params.get("otk")];
    if (token) storage.set(RUN_KEY, token);
    if (otk) code = otk;
    return Boolean(token || otk);
  }

  /** All that it has: the server prefers the token of this browser, so it is not linked twice. */
  function credential() {
    const found = { deviceToken: storage.get(DEVICE_KEY), otk: code, token: storage.get(RUN_KEY) };
    sent = Object.fromEntries(Object.entries(found).filter(([, value]) => value));
    return { ...sent, device: { name: deviceName(userAgent) } };
  }

  function welcome(hello) {
    code = null;
    if (typeof hello.device?.token === "string") storage.set(DEVICE_KEY, hello.device.token);
    if (typeof hello.token === "string") storage.set(RUN_KEY, hello.token);
    // With a token of its own, the one that opens everything is no longer needed here.
    else if (hello.device) storage.remove(RUN_KEY);
  }

  /**
   * Forgets the token of the run if another tab did not bring a new one. That of this browser stays:
   * the same address can lead to another machine (an SSH tunnel), or the list be broken for now. A
   * revoked one opens nothing, and linking again replaces it.
   */
  function refuse() {
    code = null;
    if (storage.get(RUN_KEY) === sent.token) storage.remove(RUN_KEY);
  }

  return {
    readHash,
    isLinked: () => Boolean(storage.get(DEVICE_KEY)),
    credential,
    welcome,
    refuse,
    setToken: (token) => storage.set(RUN_KEY, token),
    setCode: (next) => {
      code = typeof next === "string" && next ? next : null;
    },
    /** What was refused was only the code of a QR. */
    hadOnlyCode: () => Object.keys(sent).every((name) => name === "otk" || name === "device") && "otk" in sent,
    hadCredential: () => Object.keys(sent).length > 0,
  };
}

/** What a scanned QR carries for this origin: a one-time code or token, another host, or nothing. */
export function scannedCredential(text, origin) {
  let url;
  let own;
  try {
    url = new URL(String(text ?? "").trim());
    own = new URL(origin);
  } catch {
    return null;
  }
  if (!["http:", "https:"].includes(url.protocol) || !["http:", "https:"].includes(own.protocol)) return null;
  if (url.origin !== own.origin) return { other: url.host };
  const params = new URLSearchParams(url.hash.replace(/^#/, ""));
  const otk = params.get("otk");
  if (otk) return { otk };
  const token = params.get("token");
  if (token) return { token };
  return null;
}
