// What the agents of a Space did in its memory or told each other (D71), as the user reads it.

import { getLang, t } from "@/lib/i18n.js";

const STATES = () => ({ open: t("libre"), doing: t("en curso"), done: t("terminada") });

/** Who did it, and to whom if it is a message. */
export function eventAuthor({ by, channel, to = [] }) {
  // What the core calls a terminal without an agent.
  const name = (who) => ({ someone: t("Una terminal"), user: t("Tú") })[who] ?? who ?? t("Tú");
  const from = name(by);
  if (!channel) return from;
  const target = { space: t("todo el espacio"), global: t("todos"), topic: `#${to[0]}` }[channel] ?? [...new Set(to.map(name))].join(", ");
  return `${from} → ${target}`;
}

export function eventText({ kind, what, state }) {
  if (kind === "topic") return t("guardó «{topic}»", { topic: what });
  if (kind === "decision") return t("decidió: {title}", { title: what });
  if (kind === "task") return t("tarea {task} · {state}", { task: what, state: STATES()[state] ?? state });
  if (kind === "plan") return t("cambió el plan «{plan}»", { plan: what });
  if (kind === "result") return t("terminó un turno");
  if (kind === "outside") return t("cambios hechos a mano");
  return what;
}

/** How many events are newer than the one the user last saw. With none seen, all. */
export function unseenCount(events, seenId) {
  const at = events.findIndex((event) => event.id === seenId);
  return at < 0 ? events.length : at;
}

/** The chips over the list. */
export const filterOptions = () => [
  { value: "all", label: t("Todo") },
  { value: "messages", label: t("Mensajes") },
  { value: "memory", label: t("Memoria") },
  { value: "tasks", label: t("Tareas") },
];

const BOLD = /(?<![\p{L}\p{N}*])\*\*(?=\S)(.+?)(?<=\S)\*\*(?![\p{L}\p{N}*])/gu;
const ITALIC = /(?<![\p{L}\p{N}*])\*(?=[^\s*])([^*]*[^\s*])\*(?![\p{L}\p{N}*])/gu;
const UNDERLINED = /(?<![\p{L}\p{N}_])(_{1,2})(?=[^\s_])(.+?)(?<=[^\s_])\1(?![\p{L}\p{N}_])/gu;
const DUNDER = /^__\w+__$/;
/** Of a text that was cut before it closed. */
const OPEN_BOLD = /(?<![\p{L}\p{N}*])\*\*(?=[^\s*][^*]*…$)/u;

const withoutEmphasis = (text) =>
  text.replace(BOLD, "$1").replace(ITALIC, "$1").replace(UNDERLINED, (all, _, inside) => (DUNDER.test(all) ? all : inside)).replace(OPEN_BOLD, "");

/** Markdown as one plain line: no marks, and names such as `a_b_c`, `__init__`, `2 ** 8` or `*.js` intact. */
export function plainText(markdown) {
  // What is in backticks is literal, and can be inside of a bold text.
  const literals = [];
  const lines = String(markdown ?? "")
    .replace(/\uE000/g, "")
    .replace(/(?:```|~~~)(?:[\w+.-]+(?=\s))?/g, " ")
    .replace(/`([^`\n]+)`/g, (_, code) => (literals.push(code), "\uE000"))
    .split(/\r?\n|\r/)
    .map((line) =>
      line
        .trim()
        .replace(/^(?:>\s*)+/, "")
        .replace(/^(?:[-*+]|\d+[.)])\s+/, "")
        .replace(/(^|\s)#{1,6}(?=\s)/g, "$1")
        .replace(/!?\[([^[\]]*)\]\((?:[^()]|\([^()]*\))*\)/g, "$1"),
    );
  return withoutEmphasis(lines.join(" ")).replaceAll("`", "").replace(/\uE000/g, () => literals.shift()).replace(/\s+/g, " ").trim();
}

const classOf = (event) => (event.kind === "message" ? "messages" : event.kind === "task" ? "tasks" : "memory");

export function filterEvents(events, filter) {
  if (!["messages", "memory", "tasks"].includes(filter)) return events;
  return events.filter((event) => classOf(event) === filter);
}

const keyOf = (event) => JSON.stringify([event.by, event.terminal, classOf(event), event.channel, event.to]);
const dayOf = (event) => new Date(event.at * 1000).toDateString();

/**
 * What one agent did in a row, as `{ id, events, count, day }`. Its id is the one of its oldest event,
 * so it stays when another arrives. A group does not go from one day to the next.
 */
export function groupEvents(events) {
  const groups = [];
  let last = null;
  for (const event of events) {
    const [key, day] = [keyOf(event), dayOf(event)];
    if (last?.key !== key || last.group.day !== day) {
      last = { key, group: { events: [], day } };
      groups.push(last.group);
    }
    last.group.events.push(event);
    Object.assign(last.group, { id: event.id, count: last.group.events.length });
  }
  return groups;
}

/** «Hoy», «Ayer» or the date. */
export function dayTitle(at, now) {
  const [day, today] = [at, now].map((unix) => new Date(unix * 1000));
  if (day.toDateString() === today.toDateString()) return t("Hoy");
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  if (day.toDateString() === yesterday.toDateString()) return t("Ayer");
  return day.toLocaleDateString(getLang(), { day: "numeric", month: "long", ...(day.getFullYear() === today.getFullYear() ? {} : { year: "numeric" }) });
}

const unique = (texts) => [...new Set(texts)];

export function groupText({ events }) {
  const [newest] = events;
  if (events.length === 1) return plainText(eventText(newest));
  if (newest.kind === "message") return t("{n} mensajes: {text}", { n: events.length, text: plainText(newest.what) });
  const isAll = (kind) => events.every((event) => event.kind === kind);
  const isOneKind = isAll("task") || isAll("topic") || isAll("decision");
  const names = unique(events.map((event) => plainText(isOneKind ? event.what : eventText(event))));
  // The same thing many times, such as a task that is taken and ends: how it is now.
  if (names.length === 1) return plainText(eventText(newest));
  const list = { names: names.join(", ") };
  if (isAll("task")) return t("{n} tareas: {names}", { n: names.length, ...list });
  if (isAll("topic")) return t("guardó {n} temas: {names}", { n: names.length, ...list });
  if (isAll("decision")) return t("{n} decisiones: {names}", { n: names.length, ...list });
  return t("{n} cambios: {names}", { n: names.length, ...list });
}

const NO_HISTORY = { id: null, signals: [], events: [] };

/** Reads the history of the active Space, only while something shows it: `watch` starts it and returns how to stop it. */
export function createHistory({ spaceOf, read, onChange }) {
  let shown = 0;
  let seq = 0;
  let timer;

  async function load() {
    clearTimeout(timer);
    const mine = ++seq;
    if (!shown) return;
    const { id, host, name, cwd } = spaceOf() ?? {};
    if (!id || host) return onChange(NO_HISTORY);
    const loaded = await read({ id, name, folder: cwd }).catch((e) => void console.error("space_events", e));
    if (loaded && mine === seq && spaceOf()?.id === id) onChange({ id, ...loaded });
  }

  function stop() {
    clearTimeout(timer);
    seq++;
  }

  return {
    load,
    stop,
    /** For a file that changes several times in a row. */
    loadSoon() {
      clearTimeout(timer);
      timer = setTimeout(load, 100);
    },
    watch() {
      shown++;
      load();
      return () => {
        if (--shown) return;
        stop();
        onChange(NO_HISTORY);
      };
    },
  };
}
