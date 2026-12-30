import { describe, expect, it } from "vitest";
import { panel } from "@/layout/model.js";
import { answerText, hasOpenQuestion, isHalfAnswered, MAX_ANSWER_BYTES, whyNotSend } from "@/questions/questions.js";

const asked = { agent: "claude", question: "Which one?", options: ["Postgres", "SQLite"], terminal: 7 };
const at = (state, extra = {}) => ({ ...asked, ...extra, ...state });
const claude = (state) => ({ agent: "claude", state });

describe("the answer to a question", () => {
  it("carries the question, the option and the text", () => {
    expect(answerText(at({ option: 1, draft: "\nIt is **simpler**\n" }))).toBe("Respuesta a tu pregunta «Which one?»\n\nOpción elegida: SQLite\n\nIt is **simpler**");
    expect(answerText(at({ option: 0 }))).toMatch(/Postgres$/);
    expect(answerText(at({ option: null, draft: "None" }))).toBe("Respuesta a tu pregunta «Which one?»\n\nNone");
  });

  it("is sent with an option, a text or both, but never empty", () => {
    for (const state of [{ option: 0 }, { draft: "a" }, { option: 1, draft: "a" }]) expect(whyNotSend(at(state), claude("done"))).toBeNull();
    for (const state of [{}, { option: null, draft: " \n" }]) expect(whyNotSend(at(state), claude("done"))).toMatch(/Elige/);
  });

  it("only goes to the agent that asked, when its turn is over", () => {
    const why = (agent) => whyNotSend(at({ option: 0 }), agent);
    expect([why(claude("done")), why(claude("idle"))]).toEqual([null, null]);
    expect(why(claude("working"))).toMatch(/turno/);
    expect(why(claude("waiting")), "a permission request may be on the screen").toMatch(/aviso/);
    expect(why({ agent: "codex", state: "done" })).toMatch(/otro agente/);
    expect(why(null)).toMatch(/ya no está/);
  });

  it("has a limit in bytes", () => {
    const why = (draft) => whyNotSend(at({ draft }), claude("done"));
    expect(why("é".repeat(MAX_ANSWER_BYTES / 2))).toBeNull();
    expect(why(`${"é".repeat(MAX_ANSWER_BYTES / 2)}a`)).toMatch(/larga/);
  });
});

describe("an open question", () => {
  const ws = (state, host) => ({ spaces: [{ host, tabs: [{ tree: panel("question", at(state)) }] }] });
  it("is one without an answer, of a terminal of this machine", () => {
    expect(hasOpenQuestion(ws({}), 7)).toBe(true);
    expect([hasOpenQuestion(ws({ answered: "sent" }), 7), hasOpenQuestion(ws({}), 8), hasOpenQuestion(ws({}, "pi"), 7), hasOpenQuestion(null, 7)]).toEqual([false, false, false, false]);
  });

  it("is half answered once the user chose or wrote something", () => {
    const half = (state) => isHalfAnswered(panel("question", at(state)));
    expect([half({}), half({ option: null, draft: " " }), half({ option: 0, answered: "sent" })]).toEqual([false, false, false]);
    expect([half({ option: 0 }), half({ draft: "a" })]).toEqual([true, true]);
  });
});
