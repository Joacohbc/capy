// The memory that the agents of a Space share (`capy_core::space_memory`): Rust reads and writes
// it, also without the window (D83); the window says which Space it is about and gives the texts of its README.md, which the user reads.

import { t } from "@/lib/i18n.js";

export const spaceOfMemory = ({ id, name, cwd }) => ({ id, name, folder: cwd });

export const memoryOf = (space) => ({
  space: spaceOfMemory(space),
  texts: {
    title: t("Memoria de «{name}»"),
    generated: t("capy genera esta página cada vez que un agente guarda algo: lo que escribas aquí se reemplaza y queda en el historial de git. Los demás archivos sí puedes editarlos, salvo space.json."),
    edit: t("Para escribirlas, ábrelas y pulsa «Raw» arriba en el panel; si es angosto, «Ver texto (raw)» en el menú «⋯»."),
    instructions: t("Tus instrucciones para los agentes de este espacio"),
    config: t("Datos de este espacio, que capy mantiene al día"),
    plans: t("Planes"),
    topics: t("Temas"),
    none: t("Los agentes todavía no guardaron ningún tema."),
    decisions: t("Decisiones: {n}"),
    tasks: t("Tareas pendientes: {n}"),
    sessions: t("Resultados: {n}"),
    more: t("y {n} más, en la misma carpeta"),
    place: t("Todos los archivos están en {folder}"),
    broken: t("{file} no es válido: corrígelo para que los agentes puedan usarlo"),
  },
});
