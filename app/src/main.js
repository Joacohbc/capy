import { mount } from "svelte";
import { invoke, isWebMode, showNotice, transportReady } from "@/lib/ipc.js";
import { renewPush } from "@/lib/push.js";
import { registerWorker } from "@/lib/pwa.js";
import { parseSettings } from "@/lib/settings.js";
import { resolveLang, setLang, t } from "@/lib/i18n.js";
import "@fontsource-variable/inter/wght.css";
import "@/theme.css";
import "@/plugins/kit.css";

// Bundled fonts only download when used; requesting them now makes document.fonts.ready wait,
// so terminal canvases measure cells with the real font instead of the fallback.
for (const family of ["MonaspiceXe Nerd Font Mono", "MonaspiceRn Nerd Font Mono", "MonaspiceKr Nerd Font Mono"]) {
  for (const weight of ["", "bold "]) document.fonts?.load(`${weight}13px "${family}"`).catch(() => {});
}

// Surface uncaught UI errors in the process log (printed by bench_mark when CAPY_BENCH=1).
const report = (label, error) => invoke("bench_mark", { label: `error ${label}: ${error?.message ?? error} @ ${error?.stack?.split("\n")[0] ?? ""}` }).catch(() => {});
window.addEventListener("error", (e) => report("uncaught", e.error ?? e.message));
window.addEventListener("unhandledrejection", (e) => report("unhandled", e.reason));

const RENEW_AGAIN_MS = 30_000;

// The language must be set before App (and every module with labels) is evaluated, so App is
// imported only after reading ui.language from settings.json.
async function start() {
  // The page that asks to enter comes before the settings.
  setLang(resolveLang(null));
  await transportReady();
  let setting = null;
  try {
    setting = parseSettings(await invoke("config_read", { name: "settings" }))["ui.language"];
  } catch {}
  setLang(resolveLang(setting));
  const { default: App } = await import("@/App.svelte");
  mount(App, { target: document.getElementById("app") });
  if (!isWebMode() || !import.meta.env.PROD) return;
  await registerWorker();
  const renew = (left) => renewPush().catch((e) => (left ? setTimeout(renew, RENEW_AGAIN_MS, left - 1) : report("push", e)));
  renew(3);
}

// A page that cannot load the app (a chunk refused by a proxy in front, a server that went
// away) says why instead of staying blank.
start().catch((e) => {
  report("start", e);
  if (isWebMode()) showNotice(`${t("No se pudo cargar capy:")} ${e?.message ?? e}`, t("Recargar"), () => location.reload());
});
