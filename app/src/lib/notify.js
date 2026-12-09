/**
 * Agent notifications in a browser (capy-web), where the desktop's notify_desktop is not
 * available: the Notification API, once the user allows it from the palette.
 */

const supported = () => typeof Notification !== "undefined";

/** "granted", "denied", "default" or "unsupported". */
export function browserNotifications() {
  return supported() ? Notification.permission : "unsupported";
}

/** Asks the browser for permission (it must come from a user action, like a palette command). */
export async function enableBrowserNotifications() {
  if (!supported()) return "unsupported";
  return Notification.requestPermission();
}

/** Shows one if allowed; `tag` replaces an earlier one from the same agent. */
export function notifyBrowser(title, body, tag) {
  if (browserNotifications() !== "granted") return false;
  try {
    const n = new Notification(title, { body, tag, icon: "/favicon.svg" });
    n.onclick = () => {
      globalThis.focus?.();
      n.close();
    };
    return true;
  } catch {
    // Browsers with only service-worker notifications (Chrome on Android) refuse the constructor.
    return false;
  }
}
