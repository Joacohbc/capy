// The memory that the agents of a Space share (`capy_core::space_memory`): Rust reads and writes
// it; the window says which Space it is about and gives the texts of its README.md, which the user reads.

import { t } from "@/lib/i18n.js";

export const memoryOf = ({ id, name, cwd }) => ({
  space: { id, name, folder: cwd },
  texts: {
    title: t("Memoria de «{name}»", { name }),
    generated: t("capy genera esta página cada vez que un agente guarda algo: lo que escribas aquí se reemplaza y queda en el historial de git. Los demás archivos sí puedes editarlos."),
    edit: t("Para escribirlas, ábrelas y pulsa «Raw» arriba en el panel."),
    instructions: t("Tus instrucciones para los agentes de este espacio"),
    config: t("Datos de este espacio que leen los agentes"),
    topics: t("Temas"),
    none: t("Los agentes todavía no guardaron ningún tema."),
    decisions: t("Decisiones: {n}"),
    tasks: t("Tareas pendientes: {n}"),
    sessions: t("Conversaciones: {n}"),
    more: t("y {n} más, en la misma carpeta"),
    broken: t("{file} no es válido: corrígelo para que los agentes puedan usarlo"),
  },
});
