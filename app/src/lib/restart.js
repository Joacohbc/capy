// What to ask before capy restarts: always possible, into the new version if there is one.

import { t, tn } from "@/lib/i18n.js";

/**
 * `update`: the state of the update, or null. `unsaved`: names of the files with changes.
 * Returns `{ refusal }`, or `{ stopDaemon, save, confirm }` with the dialogs to show, in that order.
 */
export function restartPlan(update, unsaved) {
  // The files of capy are being replaced right now.
  if (update?.state === "installing") return { refusal: t("Se está instalando una actualización: espera a que termine para reiniciar") };
  const version = update?.state === "ready" ? update.version : null;
  const stopDaemon = !!version && update.protocolChanged;
  return {
    stopDaemon,
    save: unsaved.length
      ? {
          message: tn(unsaved.length, "Hay 1 archivo sin guardar", "Hay {n} archivos sin guardar"),
          detail: version
            ? t("{files}. Se guardan antes de reiniciar en la v{version}.", { files: unsaved.join(", "), version })
            : t("{files}. Se guardan antes de reiniciar.", { files: unsaved.join(", ") }),
          action: t("Guardar y reiniciar"),
        }
      : null,
    confirm: stopDaemon
      ? {
          message: t("¿Reiniciar capy en la v{version}?", { version }),
          detail: t("Esta versión cambia el protocolo con capyd: al reiniciar se cierran las terminales abiertas."),
          action: t("Reiniciar"),
        }
      : null,
  };
}
