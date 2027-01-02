// How the state of an agent is called, in the side bar and in the chat.
import { t } from "@/lib/i18n.js";

const LABELS = { working: () => t("trabajando"), waiting: () => t("esperando"), done: () => t("terminó"), idle: () => t("inactivo") };

export const stateLabel = (state) => LABELS[state]?.() ?? state ?? "";
