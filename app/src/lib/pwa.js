/**
 * Makes the page of capy-web installable and able to say that capy does not answer (`public/sw.js`,
 * D76). Only after the app is there. If it fails (Cloudflare Access answers the file with a redirect
 * once its session ended) the one that was installed goes on.
 */
export function registerWorker(where = globalThis) {
  if (!where.isSecureContext || !where.navigator?.serviceWorker) return;
  return where.navigator.serviceWorker.register("/sw.js", { updateViaCache: "none" }).catch(() => {});
}
