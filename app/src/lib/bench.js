import { invoke } from "@tauri-apps/api/core";

let config;

export function benchConfig() {
  config ??= invoke("bench_config").catch(() => ({ enabled: false }));
  return config;
}

export function mark(label) {
  return invoke("bench_mark", { label });
}

export function percentile(values, p) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length))];
}
