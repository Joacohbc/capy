import { t } from "@/lib/i18n.js";

const STATE_KEYS = {
  idle: "inactivo",
  working: "trabajando",
  waiting: "esperando",
  done: "terminó",
};

const SOURCE_KEYS = {
  registry: "el registro de sesiones del agente",
  openFile: "el archivo abierto",
  arguments: "los argumentos de inicio",
  disk: "el archivo en disco",
  output: "salida de la terminal",
};

/** Plain-text report explaining how the daemon decided an agent's state, without screen text, paths or ids. */
export function explainReport(report, { host } = {}) {
  const stateKey = STATE_KEYS[String(report.state ?? "").toLowerCase()];
  const state = stateKey ? t(stateKey) : String(report.state ?? "");
  const rule = report.rule ? String(report.rule) : t("ninguna (decidieron la actividad, la campana y los textos)");
  const rulesVersion = report.rules_version ? String(report.rules_version) : t("no tiene reglas");
  const sourceValue = report.conversation_source;
  const source = sourceValue == null ? t("desconocido") : SOURCE_KEYS[sourceValue] ? t(SOURCE_KEYS[sourceValue]) : String(sourceValue);
  const machine = host ? t("equipo remoto") : t("este equipo");
  return [
    t("Agente: {value}", { value: report.agent ?? t("desconocido") }),
    t("Estado: {value}", { value: state }),
    t("Regla que decidió: {value}", { value: rule }),
    t("Versión de las reglas: {value}", { value: rulesVersion }),
    t("Origen del id de conversación: {value}", { value: source }),
    t("Máquina: {value}", { value: machine }),
  ].join("\n");
}
