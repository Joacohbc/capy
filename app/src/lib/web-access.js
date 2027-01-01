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

export const MAX_ALLOWED_MAIL = 20;
const MAIL_LOCAL = /^(\*|[a-z0-9_%+][a-z0-9._%+-]{0,63})$/;

/**
 * The emails a quick tunnel lets in (`alice@example.com`, `*@example.com`), split on commas or
 * spaces and lowercased; null when the list is empty or has an invalid entry (mirrors
 * capy_core::tunnel::parse_allowed_mail).
 */
export function parseAllowedMail(raw) {
  if (typeof raw !== "string") return null;
  const entries = raw.split(/[,\s]+/).map((e) => e.trim().toLowerCase()).filter(Boolean);
  if (!entries.length || entries.length > MAX_ALLOWED_MAIL) return null;
  const ok = entries.every((e) => {
    const at = e.indexOf("@");
    return at > 0 && MAIL_LOCAL.test(e.slice(0, at)) && validHostname(e.slice(at + 1));
  });
  return ok ? entries : null;
}

export const validAllowedMail = (raw) => parseAllowedMail(raw) !== null;

// Domains anyone can get an address on: `*@` one of them lets in practically anyone.
const PUBLIC_MAIL = ["gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "msn.com", "yahoo.com", "icloud.com", "me.com", "proton.me", "protonmail.com", "aol.com", "gmx.com", "gmx.net", "yandex.com", "mail.com", "zoho.com", "tutanota.com"];

/** The `*@domain` entries of the list whose domain is a public mail provider. */
export function publicMailWildcards(raw) {
  return (parseAllowedMail(raw) ?? []).filter((e) => e.startsWith("*@") && PUBLIC_MAIL.includes(e.slice(2)));
}

export const INSTALL_TAILSCALE = "https://tailscale.com/download";
export const INSTALL_CLOUDFLARED = "https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/downloads/";

/**
 * How the Cloudflare mode connects: `named` once `cloudflared tunnel login` was done, else a
 * protected `quick` tunnel, or `update` when this cloudflared has no `--allowed-mail`.
 */
export function cloudflareFlavor(info) {
  if (!info) return null;
  if (info.loggedIn) return "named";
  return info.quickProtect ? "quick" : "update";
}

/** `[{ id, label, available, reason, install? }]` for the selector; `detect` is null while detecting. */
export function accessOptions(detect) {
  const searching = t("Buscando Tailscale y cloudflared…");
  const ts = detect?.tailscale;
  const cf = detect?.cloudflared;
  const tsReason = !detect ? searching : !ts ? t("Tailscale no está instalado") : !ts.running ? t("Tailscale no está conectado (tailscale up)") : null;
  const tsInstall = detect && !ts ? INSTALL_TAILSCALE : null;
  return [
    { id: "local", label: t("Local (túnel SSH)"), available: true, reason: null },
    { id: "tailscale", label: "Tailscale", available: !tsReason && !!ts.dnsName, reason: tsReason ?? (ts.dnsName ? null : t("Tailscale no tiene MagicDNS")), install: tsInstall },
    { id: "tailscale-ip", label: t("Tailscale (IP)"), available: !tsReason && !!ts.ipv4, reason: tsReason ?? (ts.ipv4 ? null : t("Tailscale no tiene una IPv4")), install: tsInstall },
    { id: "cloudflare", label: "Cloudflare", available: !!cf, reason: !detect ? searching : cf ? null : t("cloudflared no está instalado"), install: detect && !cf ? INSTALL_CLOUDFLARED : null },
  ];
}

/** The saved mode if it can be used now, else local. */
export function effectiveMode(saved, options) {
  return options.find((o) => o.id === saved && o.available)?.id ?? "local";
}

/**
 * Whether the tunnel in the form is one that was connected before. `isOnlyKind`: without a login in
 * cloudflared only a quick tunnel is possible, and it is saved without saying that it was chosen.
 */
export function isSavedTunnel(saved, { isQuick = false, isOnlyKind = false, tunnel, hostname, mail = "" } = {}) {
  if (isQuick) return Boolean(saved?.allowedMail && (saved.quick || isOnlyKind) && saved.allowedMail === mail.trim());
  return Boolean(saved?.tunnel && saved.hostname && !saved.quick && saved.tunnel === tunnel && saved.hostname === hostname);
}

/** What the one-click phone dialog does: `show` the QR, `connect` first, or `ask` the user. */
export function phoneStep({ mode, isLive = false, isAvailable = false, isConfigured = false, isPublic = false } = {}) {
  if (isLive) return "show";
  if (!mode || mode === "local" || !isAvailable) return "ask";
  if (mode === "tailscale" || mode === "tailscale-ip") return "connect";
  if (mode === "cloudflare") return isConfigured && !isPublic ? "connect" : "ask";
  return "ask";
}

const DEFAULT_TUNNEL = "capy";
const EXAMPLE_HOST = "capy.example.com";
const ACCESS_DASHBOARD = "https://one.dash.cloudflare.com/";

/**
 * What a protected quick tunnel cannot do (Cloudflare's quick tunnel docs), shown before the
 * user opens one. A function so the texts follow the UI language.
 */
export function QUICK_TUNNEL_LIMITS() {
  return [
    t("Con correos: hoy Cloudflare corta la sesión a los pocos segundos de iniciarla, así que recargar, reconectar o cargar más archivos vuelve a pedir el código. Por eso es experimental."),
    t("Sin correos: el túnel es público y solo el token protege capy-web."),
    t("La URL cambia cada vez que se abre el túnel; se apaga al cerrarlo o al cerrar capy-web."),
    t("Solo inicio de sesión con código por correo, en un navegador: sin Google, GitHub ni grupos de tu proveedor de identidad."),
    t("Cloudflare promete sesiones de hasta 4 horas; al vencer vuelve a pedir el código (el token queda guardado en ese navegador)."),
    t("Para cambiar los correos permitidos hay que cerrar el túnel y abrir otro, con otra URL. No se puede sacar a una sola persona."),
    t("Hasta 200 peticiones a la vez y sin garantía de disponibilidad: Cloudflare lo ofrece para pruebas, no para uso continuo."),
    t("Para un dominio fijo con tu proveedor de identidad, inicia sesión en cloudflared y usa un dominio propio con Access."),
  ];
}

/**
 * What "Conectar" asks of a quick tunnel: `{ allowedMail, allowOpen }`, with `allowOpen` (public,
 * only the token in front) exactly when the list is empty; null while the list is invalid.
 */
export function quickTunnelRequest(mail) {
  const list = typeof mail === "string" ? mail.trim() : "";
  if (!list) return { allowedMail: null, allowOpen: true };
  return validAllowedMail(list) ? { allowedMail: list, allowOpen: false } : null;
}

/** Subdomain proposed for an exposed dev port (`dev-5173`): one Access app for `*.<zone>` covers them all. */
export const devSubdomain = (port) => `dev-${port}`;

/** A local address a tunnel can reach on loopback: v4 any/loopback, or v6 any/loopback (`v6` only for `::1`). */
export function loopbackTarget(target) {
  const addr = target?.addr ?? "";
  if (target?.bind === "any" || addr === "127.0.0.1" || addr === "0.0.0.0" || addr === "::") return { v6: false };
  if (addr === "::1") return { v6: true };
  return null;
}

/**
 * The URL of a dev port over the Tailscale IP, or null when the server does not listen there:
 * on every interface (`bind` any) or on that very address. A loopback-only server is out of
 * reach without a tunnel.
 */
export function devTailscaleUrl(target, ipv4) {
  if (!target || !ipv4 || !Number.isInteger(target.port)) return null;
  const reachable = target.bind === "any" || (target.bind === "ip" && target.addr === ipv4);
  return reachable ? `http://${ipv4}:${target.port}` : null;
}

/** A DNS label: what goes before the zone in the hostname (`capy` in capy.example.com). */
export function validSubdomain(label) {
  return typeof label === "string" && /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/i.test(label);
}

/**
 * `{ sub, zone }` of a hostname under one of the login's zones (the longest that matches), or
 * the default `capy` in the first zone when it is under none of them.
 */
export function splitHostname(hostname, zones = [], fallbackSub = DEFAULT_TUNNEL) {
  const host = typeof hostname === "string" ? hostname.toLowerCase() : "";
  const zone = zones.filter((z) => host.endsWith(`.${z}`)).sort((a, b) => b.length - a.length)[0];
  const sub = zone ? host.slice(0, -zone.length - 1) : "";
  if (zone && sub.split(".").every(validSubdomain)) return { sub, zone };
  return { sub: fallbackSub, zone: zones[0] ?? "" };
}

/** The hostname for `sub` (one or more labels) under `zone`, or null when either is not valid. */
export function joinHostname(sub, zone) {
  const labels = String(sub ?? "").trim().toLowerCase().split(".");
  if (!zone || !labels.every(validSubdomain)) return null;
  const host = `${labels.join(".")}.${zone}`;
  return validHostname(host) ? host : null;
}

/**
 * Steps to use one's own domain. Only the login needs a terminal (it opens Cloudflare in the
 * browser); capy creates the tunnel and points the domain at it, and Access is one form in Zero
 * Trust that capy checks before showing the URL.
 */
export function cloudflareSetup(info, hostname) {
  const host = validHostname(hostname) ? hostname : EXAMPLE_HOST;
  return [
    { text: t("Inicia sesión en Cloudflare y elige tu dominio; luego pulsa «Comprobar de nuevo»"), cmd: "cloudflared tunnel login", done: !!info?.loggedIn },
    { text: t("capy crea el túnel y apunta el dominio al pulsar Conectar"), done: false },
    { text: t("En Zero Trust → Access → Applications, crea una aplicación self-hosted para {host} con una política que solo te deje entrar a ti", { host }), link: ACCESS_DASHBOARD, done: false },
  ];
}

/** `{ text, cmd?, link? }` for a tunnel that did not come up, or null when it is ready. */
export function tunnelMessage(status, { tunnel, hostname, quick = false } = {}) {
  const name = validTunnelName(tunnel) ? tunnel : DEFAULT_TUNNEL;
  const host = validHostname(hostname) ? hostname : EXAMPLE_HOST;
  if (quick && status?.state === "unprotected") return { text: t("El túnel rápido respondió sin pedir el código por correo: se cerró.") };
  if (quick && (status?.state === "unreachable" || status?.state === "notRouted")) return { text: t("El túnel rápido no respondió a tiempo. Reintenta en un momento.") };
  switch (status?.state) {
    case "needsUpdate":
      return { text: t("Esta versión de cloudflared no protege los túneles rápidos por correo. Actualízala (2026.9.2 o posterior) o inicia sesión para usar un túnel con nombre."), link: INSTALL_CLOUDFLARED };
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
      return { text: t("{host} responde sin Cloudflare Access: el túnel se cerró. En Zero Trust → Access → Applications, crea una aplicación self-hosted para {host} con una política que solo te deje entrar a ti, y reintenta; o úsalo igual con solo el token.", { host }), link: ACCESS_DASHBOARD };
    case "unreachable":
      return { text: t("{host} no respondió. Si acabas de crear el DNS, espera un minuto y reintenta.", { host }) };
    default:
      return null;
  }
}
