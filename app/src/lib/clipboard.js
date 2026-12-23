import {
  readImage as tauriReadImage,
  readText as tauriReadText,
  writeImage as tauriWriteImage,
  writeText as tauriWriteText,
} from "@tauri-apps/plugin-clipboard-manager";
import { isTauriRuntime } from "@/lib/ipc.js";
import { t } from "@/lib/i18n.js";

export async function readText() {
  if (isTauriRuntime()) return tauriReadText();
  if (navigator.clipboard?.readText) return navigator.clipboard.readText();
  return "";
}

export async function writeText(text) {
  if (isTauriRuntime()) return tauriWriteText(text);
  if (navigator.clipboard?.writeText) return navigator.clipboard.writeText(text);
}

export async function readImage() {
  if (isTauriRuntime()) return tauriReadImage();
  throw new Error(t("Pegar imágenes no está disponible en modo web"));
}

export const canWriteImage = () => isTauriRuntime() || Boolean(navigator.clipboard?.write && globalThis.ClipboardItem);

/** Takes a PNG, possibly pending: browsers only allow the copy when it starts inside the click. */
export async function writeImage(image) {
  if (isTauriRuntime()) {
    const png = await image;
    return tauriWriteImage(png instanceof Blob ? new Uint8Array(await png.arrayBuffer()) : png);
  }
  const blob = image instanceof Uint8Array ? new Blob([image], { type: "image/png" }) : image;
  return navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
}
