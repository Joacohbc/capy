// Remote access to capy-web (D47): which modes the dialog offers from what the machine has, and
// what it says when a tunnel is not ready. The validation mirrors capy_core::tunnel.
import { t } from "@/lib/i18n.js";

export const MODES = ["local", "tailscale", "tailscale-ip", "cloudflare"];

const LABEL = (tunnel) => /^[a-z0-9-]{1,63}$/.test(tunnel) && !tunnel.startsWith("-") && !tunnel.endsWith("-");

/** A DNS name: lowercase labels, at least two, no scheme/port/path, not an IP. */
export function validHostname(host) {
  if (typeof host !== "string" || !host || host.length > 253) return false;
  const labels = host.split(".");
  return labels.length >= 2 && labels.every(LABEL) && !/^\d+$/.test(labels.at(-1));
}

/** A tunnel name or UUID that cannot read as a flag. */
export function validTunnelName(name) {
  return typeof name === "string" && /^[A-Za-z0-9_][A-Za-z0-9._-]{0,63}$/.test(name);
}

/** `[{ id, label, available, reason }]` for the selector; `detect` is null while detecting. */
export function accessOptions(detect) {
  const searching = t("Buscando Tailscale y cloudflared…");
  const ts = detect?.tailscale;
  const cf = detect?.cloudflared;
  const tsReason = !detect ? searching : !ts ? t("Tailscale no está instalado") : !ts.running ? t("Tailscale no está conectado (tailscale up)") : null;
  return [
    { id: "local", label: t("Local (túnel SSH)"), available: true, reason: null },
    { id: "tailscale", label: "Tailscale", available: !tsReason && !!ts.dnsName, reason: tsReason ?? (ts.dnsName ? null : t("Tailscale no tiene MagicDNS")) },
    { id: "tailscale-ip", label: t("Tailscale (IP)"), available: !tsReason && !!ts.ipv4, reason: tsReason ?? (ts.ipv4 ? null : t("Tailscale no tiene una IPv4")) },
    { id: "cloudflare", label: "Cloudflare", available: !!cf, reason: !detect ? searching : cf ? null : t("cloudflared no está instalado") },
  ];
}

/** The saved mode if it can be used now, else local. */
export function effectiveMode(saved, options) {
  return options.find((o) => o.id === saved && o.available)?.id ?? "local";
}

const DEFAULT_TUNNEL = "capy";
const EXAMPLE_HOST = "capy.example.com";
const ACCESS_DASHBOARD = "https://one.dash.cloudflare.com/";

/** One-time setup of a named tunnel behind Cloudflare Access, as commands to copy. */
export function cloudflareSetup(info, tunnel, hostname) {
  const name = validTunnelName(tunnel) ? tunnel : DEFAULT_TUNNEL;
  const host = validHostname(hostname) ? hostname : EXAMPLE_HOST;
  return [
    { text: t("Inicia sesión en Cloudflare y elige tu dominio"), cmd: "cloudflared tunnel login", done: !!info?.loggedIn },
    { text: t("Crea el túnel"), cmd: `cloudflared tunnel create ${name}`, done: !!info?.tunnels?.includes(name) },
    { text: t("Apunta el dominio al túnel"), cmd: `cloudflared tunnel route dns ${name} ${host}`, done: false },
    { text: t("En Zero Trust → Access → Applications, crea una aplicación self-hosted para {host} con una política que solo te deje entrar a ti", { host }), link: ACCESS_DASHBOARD, done: false },
  ];
}

/** `{ text, cmd?, link? }` for a tunnel that did not come up, or null when it is ready. */
export function tunnelMessage(status, { tunnel, hostname } = {}) {
  const name = validTunnelName(tunnel) ? tunnel : DEFAULT_TUNNEL;
  const host = validHostname(hostname) ? hostname : EXAMPLE_HOST;
  switch (status?.state) {
    case "needsEnable": {
      const link = /^https:\/\/login\.tailscale\.com\//.test(status.url ?? "") ? status.url : null;
      return { text: t("Habilita HTTPS (Serve) en tu tailnet y vuelve a intentar."), link };
    }
    case "needsOperator":
      return { text: t("Tailscale necesita que tu usuario sea operador para servir sin root. Ejecuta una vez:"), cmd: "sudo tailscale set --operator=$USER" };
    case "needsLogin":
      return { text: t("cloudflared no tiene sesión iniciada. Ejecuta:"), cmd: "cloudflared tunnel login" };
    case "notFound":
      return { text: t("El túnel «{name}» no existe en tu cuenta. Créalo con:", { name }), cmd: `cloudflared tunnel create ${name}` };
    case "notRouted":
      return { text: t("{host} no apunta al túnel. Ejecuta:", { host }), cmd: `cloudflared tunnel route dns ${name} ${host}` };
    case "unprotected":
      return { text: t("{host} responde sin Cloudflare Access: el túnel se cerró. Crea la aplicación de Access (paso 4 de la configuración) y reintenta, o úsalo igual con solo el token.", { host }) };
    case "unreachable":
      return { text: t("{host} no respondió. Si acabas de crear el DNS, espera un minuto y reintenta.", { host }) };
    default:
      return null;
  }
}
