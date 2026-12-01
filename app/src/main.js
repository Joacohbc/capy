import { mount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import App from "./App.svelte";
import "@fontsource-variable/inter/wght.css";
import "./theme.css";
import "./plugins/kit.css";

// Bundled fonts only download when used; requesting them now makes document.fonts.ready wait,
// so terminal canvases measure cells with the real font instead of the fallback.
for (const family of ["MonaspiceXe Nerd Font Mono", "MonaspiceRn Nerd Font Mono", "MonaspiceKr Nerd Font Mono"]) {
  for (const weight of ["", "bold "]) document.fonts?.load(`${weight}13px "${family}"`).catch(() => {});
}

// Surface uncaught UI errors in the process log (printed by bench_mark when CAPY_BENCH=1).
const report = (label, error) => invoke("bench_mark", { label: `error ${label}: ${error?.message ?? error} @ ${error?.stack?.split("\n")[0] ?? ""}` }).catch(() => {});
window.addEventListener("error", (e) => report("uncaught", e.error ?? e.message));
window.addEventListener("unhandledrejection", (e) => report("unhandled", e.reason));

mount(App, { target: document.getElementById("app") });
