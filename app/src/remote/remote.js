// Pure helpers for remote SSH spaces, host validation, agent session keys and recent hosts.
import { t } from "@/lib/i18n.js";

export const MAX_SSH_HOST_LEN = 256;
export const MAX_RECENT_REMOTES = 20;

const FORBIDDEN_HOST_CHARS = /[\x00-\x1f\x7f\s;&|$`'"\\<>()*?{}]/;

/** Validates and normalizes an SSH host string (same rules as `capy_core::ssh::parse_target`). */
export function cleanSshHost(raw) {
  if (typeof raw !== "string") return null;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > MAX_SSH_HOST_LEN) return null;
  if (trimmed.startsWith("-") || FORBIDDEN_HOST_CHARS.test(trimmed)) return null;
  if (trimmed.includes("/")) return null;
  return trimmed;
}

/** Composite key for agent/session maps so multiple daemons (local + N SSH hosts) never collide. */
export function sessionKey(host, sessionId) {
  return `${host ? host : "local"}:${sessionId}`;
}

/** Records a recently used remote `{ host, cwd }` at the front of the list (capped at 20). */
export function recordRecentRemote(list, entry) {
  const host = cleanSshHost(entry?.host);
  if (!host) return Array.isArray(list) ? list : [];
  const cwd = typeof entry?.cwd === "string" && entry.cwd ? entry.cwd : "/";
  const prev = Array.isArray(list) ? list : [];
  return [{ host, cwd }, ...prev.filter((r) => r?.host !== host)].slice(0, MAX_RECENT_REMOTES);
}

/** Human-readable progress label for `ssh-progress` stages emitted during bootstrap. */
export function remoteStageLabel(stage) {
  switch (stage) {
    case "probing":
      return t("Comprobando servidor remoto…");
    case "stopping_old_daemon":
      return t("Deteniendo capyd anterior…");
    case "installing":
      return t("Instalando capyd en el servidor…");
    case "connecting":
      return t("Conectando con capyd remoto…");
    case "ready":
      return t("Conectado");
    default:
      return t("Conectando por SSH…");
  }
}

/** Short display label for a space's SSH connection state. */
export function remoteStatusLabel(status) {
  switch (status) {
    case "connected":
      return t("Conectado");
    case "reconnecting":
      return t("Reconectando…");
    case "auth_error":
      return t("Error de autenticación SSH");
    case "error":
      return t("Sin conexión SSH");
    default:
      return t("Conectando…");
  }
}
