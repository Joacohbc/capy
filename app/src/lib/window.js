import { getCurrentWindow as tauriGetCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview as tauriGetCurrentWebview } from "@tauri-apps/api/webview";
import { open as tauriOpenDialog, save as tauriSaveDialog } from "@tauri-apps/plugin-dialog";
import { isTauriRuntime } from "@/lib/ipc.js";

const WEB_WINDOW_STUB = {
  async setTitle(title) {
    if (typeof document !== "undefined") document.title = title;
  },
  async isMaximized() {
    return false;
  },
  async minimize() {},
  async toggleMaximize() {},
  async close() {},
  async startDragging() {},
  async startResizeDragging() {},
  async onResized() {
    return () => {};
  },
};

const WEB_WEBVIEW_STUB = {
  async onDragDropEvent() {
    return () => {};
  },
};

export function getCurrentWindow() {
  return isTauriRuntime() ? tauriGetCurrentWindow() : WEB_WINDOW_STUB;
}

export function getCurrentWebview() {
  return isTauriRuntime() ? tauriGetCurrentWebview() : WEB_WEBVIEW_STUB;
}

export async function openDialog(options) {
  if (isTauriRuntime()) return tauriOpenDialog(options);
  return null;
}

export async function saveDialog(options) {
  if (isTauriRuntime()) return tauriSaveDialog(options);
  return null;
}
