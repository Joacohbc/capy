// The service worker of capy-web (D76). It never keeps the app, only one page that says that capy does
// not answer: a new version can never be hidden by what it keeps. Everything that is not opening a
// page (files, plugins, uploads, the WebSocket) goes straight to the network.

const CACHE = "capy-offline";
const PAGE = "/offline.html";
/** What a proxy in front (Cloudflare, nginx) answers when capy-web is not behind it. */
const NO_SERVER = new Set([502, 504, 521, 522, 523, 524, 530]);

async function keepPage() {
  const cache = await caches.open(CACHE);
  await cache.add(new Request(PAGE, { cache: "reload" }));
}

async function open(event) {
  try {
    // As it came, with `redirect: "manual"`: the browser itself follows the sign-in of Cloudflare Access.
    const answer = await fetch(event.request);
    if (!NO_SERVER.has(answer.status)) {
      if (answer.ok) event.waitUntil(keepPage().catch(() => {}));
      return answer;
    }
    return (await caches.match(PAGE)) ?? answer;
  } catch (error) {
    const page = await caches.match(PAGE);
    if (page) return page;
    throw error;
  }
}

self.addEventListener("install", (event) => event.waitUntil(keepPage().then(() => self.skipWaiting())));
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (event) => {
  // `document`: not the page of a plugin inside of an iframe.
  if (event.request.mode === "navigate" && event.request.destination === "document") event.respondWith(open(event));
});
