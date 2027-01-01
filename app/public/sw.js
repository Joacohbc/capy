// The service worker of capy-web (D76). It never keeps the app, only one page that says that capy does
// not answer: a new version can never be hidden by what it keeps. Everything that is not opening a
// page (files, plugins, uploads, the WebSocket) goes straight to the network.

const CACHE = "capy-offline";
const PAGE = "/offline.html";
/** What a proxy in front (Cloudflare, nginx) answers when capy-web is not behind it. */
const NO_SERVER = new Set([502, 504, 521, 522, 523, 524, 530]);

/** Only the one of capy: what is in front (Cloudflare Access) can answer with its sign-in. */
async function keepPage() {
  const page = await fetch(PAGE, { cache: "reload", redirect: "manual" });
  if (!page.ok || !isOfCapy(page)) throw new Error("the page without a connection is not there");
  await (await caches.open(CACHE)).put(PAGE, page);
}

/** Of this cache: another program may have used this address before. */
const keptPage = () => caches.match(PAGE, { cacheName: CACHE }).catch(() => null);

const isOfCapy = (answer) => answer.headers.get("X-Capy-Web") === "1";

async function open(event) {
  let answer;
  try {
    // As it came, with `redirect: "manual"`: the browser itself follows the sign-in of Cloudflare Access.
    answer = await fetch(event.request);
  } catch (error) {
    const page = await keptPage();
    if (page) return page;
    throw error;
  }
  if (NO_SERVER.has(answer.status)) return (await keptPage()) ?? answer;
  try {
    if (answer.ok && isOfCapy(answer)) event.waitUntil(keepPage().catch(() => {}));
  } catch {
    // So slow that the browser no longer waits for the worker: the page is good all the same.
  }
  return answer;
}

self.addEventListener("install", (event) => event.waitUntil(keepPage().then(() => self.skipWaiting())));
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (event) => {
  const { method, mode, destination } = event.request;
  // `document`: not the page of a plugin inside of an iframe.
  if (method === "GET" && mode === "navigate" && destination === "document") event.respondWith(open(event));
});

// A notice of an agent (D76). The browser asks that every push is seen, also one that cannot be read.
async function show(data) {
  let told = {};
  try {
    told = Object(data.json());
  } catch {}
  const isSpanish = self.navigator.language?.startsWith("es");
  await self.registration.showNotification(told.title || (isSpanish ? "capy tiene un aviso" : "capy has a notice"), {
    body: told.text ?? "",
    tag: told.id,
    icon: "/pwa/icon-192.png",
    data: { id: told.id },
  });
}

/** To the window that is open, which goes to where the notice comes from; or a new one. */
async function goTo(id) {
  const pages = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
  // Not the page of a plugin inside of it.
  const page = pages.find((one) => one.frameType !== "nested");
  if (!page) return self.clients.openWindow(id ? `/?notice=${encodeURIComponent(id)}` : "/");
  page.postMessage({ type: "notice", id });
  await page.focus();
}

self.addEventListener("push", (event) => event.waitUntil(show(event.data)));
self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(goTo(event.notification.data?.id));
});
