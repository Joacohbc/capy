import {
  readImage as tauriReadImage,
  readText as tauriReadText,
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
