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

export function createWebLogin({ storage, userAgent }) {
  let code = null;
  let sent = null;

  /** Keeps what the address brings. Whether there was something, which has to leave the address. */
  function readHash(hash) {
    const params = new URLSearchParams((hash ?? "").replace(/^#/, ""));
    const [token, otk] = [params.get("token"), params.get("otk")];
    if (token) storage?.setItem(RUN_KEY, token);
    if (otk) code = otk;
    return Boolean(token || otk);
  }

  /** All that it has: the server prefers the token of this browser, so it is not linked twice. */
  function credential() {
    const found = { deviceToken: storage?.getItem(DEVICE_KEY), otk: code, token: storage?.getItem(RUN_KEY) };
    sent = Object.fromEntries(Object.entries(found).filter(([, value]) => value));
    return { ...sent, device: { name: deviceName(userAgent) } };
  }

  function welcome(hello) {
    code = null;
    if (typeof hello.device?.token === "string") storage?.setItem(DEVICE_KEY, hello.device.token);
    if (typeof hello.token === "string") storage?.setItem(RUN_KEY, hello.token);
    // With a token of its own, the one that opens everything is no longer needed here.
    else if (storage?.getItem(DEVICE_KEY) && !hello.deviceError) storage.removeItem(RUN_KEY);
  }

  /** `unreadable`: the list of devices is broken, and its token will be good again. */
  function refuse(reason) {
    code = null;
    storage?.removeItem(RUN_KEY);
    if (reason !== "unreadable") storage?.removeItem(DEVICE_KEY);
  }

  return {
    readHash,
    credential,
    welcome,
    refuse,
    setToken: (token) => storage?.setItem(RUN_KEY, token),
    hadCredential: () => Boolean(sent && Object.keys(sent).length),
  };
}
