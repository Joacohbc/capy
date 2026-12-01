import { mount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import App from "./App.svelte";
import "@fontsource-variable/inter/wght.css";
import "./theme.css";
import "./plugins/kit.css";

// Surface uncaught UI errors in the process log (printed by bench_mark when CAPY_BENCH=1).
const report = (label, error) => invoke("bench_mark", { label: `error ${label}: ${error?.message ?? error} @ ${error?.stack?.split("\n")[0] ?? ""}` }).catch(() => {});
window.addEventListener("error", (e) => report("uncaught", e.error ?? e.message));
window.addEventListener("unhandledrejection", (e) => report("unhandled", e.reason));

mount(App, { target: document.getElementById("app") });
