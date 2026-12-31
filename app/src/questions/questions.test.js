import { describe, expect, it } from "vitest";
import { panel } from "@/layout/model.js";
import { answerText, draftPatch, hasOpenQuestion, isHalfAnswered, MAX_ANSWER_BYTES, mergeAnswer, questionOf, savedAnswer, stillAsked, takesPatch, whyNotSend } from "@/questions/questions.js";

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
    for (const state of [{ option: 0 }, { draft: "a" }, { isWriting: true }, { option: 1, draft: "a" }]) expect(whyNotSend(at(state), claude("done"))).toBeNull();
    for (const state of [{}, { option: null, draft: " \n" }]) expect(whyNotSend(at(state), claude("done"))).toMatch(/Elige/);
    expect(whyNotSend(at({ options: [] }), claude("done"))).toBe("Escribe una respuesta");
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

  it("keeps a text over the limit out of the layout, and is not sent without it", () => {
    const long = `${"é".repeat(MAX_ANSWER_BYTES / 2)}a`;
    expect(draftPatch("ok")).toEqual({ draft: "ok", isWriting: false, isTooLong: false });
    expect(draftPatch(long)).toEqual({ isWriting: false, isTooLong: true });
    expect(whyNotSend(at({ draft: "old text", ...draftPatch(long) }), claude("done"))).toMatch(/larga/);
  });

  it("is the last one of its terminal, also when an older one comes back", () => {
    const tab = (id, state) => ({ id, tree: { type: "panel", id: `p-${id}`, kind: "question", state: { id, terminal: 7, agent: "claude", ...state } } });
    const both = { spaces: [{ tabs: [tab("0001"), tab("0002", { answered: "sent" })] }] };
    expect(questionOf(both, 7).panel.id).toBe("p-0002");
    expect(hasOpenQuestion(both, 7, "claude")).toBe(false);
    expect(whyNotSend(at({ option: 0 }), claude("done"), false)).toMatch(/otra pregunta/);
  });

  it("ends with the same delivery in every window", () => {
    const [a, b] = [at({ id: "q1", answered: "taken" }), at({ id: "q1", answered: "sent" })];
    expect([mergeAnswer(a, b).answered, mergeAnswer(b, a).answered]).toEqual(["sent", "sent"]);
    expect(mergeAnswer(at({ id: "q1" }), at({ id: "q1" }))).not.toHaveProperty("answered");
  });

  it("is found in any tab, by its panel and its question", () => {
    const ws = { spaces: [{ tabs: [{ tree: { type: "panel", id: "a", state: {} } }, { tree: { type: "split", a: { type: "panel", id: "p", state: { id: "q1" } }, b: { type: "panel", id: "b", state: {} } } }] }] };
    const takes = (panelId, id, patch = { draft: "a" }) => takesPatch(ws, panelId, id, patch);
    expect([takes("p", "q1"), takes("p", "q2"), takes("gone", "q1")]).toEqual([true, false, false]);
    for (const [answered, does] of [["sent", false], ["typed", false], ["taken", true]]) {
      ws.spaces[0].tabs[1].tree.a.state.answered = answered;
      expect([takes("p", "q1"), takes("p", "q1", { answered: "sent" })], "what the agent received stays").toEqual([does, true]);
    }
  });

  it("is followed by Enter only while the agent that asked stays in sight", () => {
    const asked = { 7: "q1", 8: "q2" };
    expect(stillAsked(asked, 7, "claude", "claude")).toBe(asked);
    for (const next of [null, undefined, "codex"]) expect(stillAsked(asked, 7, "claude", next)).toEqual({ 7: null, 8: "q2" });
    expect(stillAsked(asked, 7, undefined, "claude")).toBe(asked);
    expect(stillAsked(asked, 9, "claude", null)).toBe(asked);
  });

  it("takes from the other client what did not change here", () => {
    const base = at({ id: "q1", option: 1, draft: "abc" });
    const theirs = at({ id: "q1", option: 0, draft: "abc def" });
    expect(mergeAnswer(base, theirs, base)).toMatchObject({ option: 0, draft: "abc def" });
    expect(mergeAnswer({ ...base, draft: "here" }, theirs, base)).toMatchObject({ option: 0, draft: "here" });
    expect(mergeAnswer({ ...base, option: null }, base, base).option).toBeNull();
    expect(savedAnswer(at({ draft: "a", isWriting: true, isTooLong: true }))).toEqual(at({ draft: "a" }));
  });

  it("is not lost when another client saves the same Space", () => {
    const mine = at({ id: "q1", option: 1, draft: "mine", answered: "sent" });
    expect(mergeAnswer(mine, at({ id: "q1" }))).toEqual(mine);
    expect(mergeAnswer(at({ id: "q1", draft: "mine" }), at({ id: "q1", draft: "old", answered: "sent" }))).toMatchObject({ draft: "old", answered: "sent" });
    const newer = at({ id: "q2" });
    expect(mergeAnswer(mine, newer)).toBe(newer);
    expect(mergeAnswer(newer, mine), "asked here since the other client read the Space").toBe(newer);
  });

  it("shows what the agent received, not what another window was writing", () => {
    const [sent, other] = [at({ id: "q1", option: 0, draft: "X", answered: "sent" }), at({ id: "q1", option: 1, draft: "Y" })];
    for (const merged of [mergeAnswer(sent, other), mergeAnswer(other, sent), mergeAnswer({ ...other, answered: "taken" }, sent)]) expect(merged).toEqual(sent);
  });

  it("keeps what the user was writing when another window shows a newer question", () => {
    const writing = at({ id: "q1", option: 1, draft: "half" });
    const newer = at({ id: "q2" });
    for (const merged of [mergeAnswer(writing, newer), mergeAnswer(newer, writing)]) expect(merged).toEqual({ ...newer, draft: "half" });
    expect(mergeAnswer(writing, at({ id: "q2", draft: "other" })).draft).toBe("other");
    expect(mergeAnswer(writing, newer, { ...writing, draft: "ha" }).draft).toBe("half");
    expect(mergeAnswer(writing, newer, writing), "the other window knew it, and sent it before the next question").toBe(newer);
    for (const next of [at({ id: "q2", answered: "sent" }), at({ id: "q2", agent: "codex" })]) expect(mergeAnswer(writing, next)).toBe(next);
  });
});

describe("an open question", () => {
  const ws = (state, host) => ({ spaces: [{ host, tabs: [{ tree: panel("question", at(state)) }] }] });
  it("is one without an answer, of a terminal of this machine", () => {
    expect(hasOpenQuestion(ws({}), 7, "claude")).toBe(true);
    expect(hasOpenQuestion(ws({}), 7, "codex"), "another agent in the same terminal").toBe(false);
    expect(hasOpenQuestion(ws({ answered: "taken" }), 7, "claude"), "another window answered").toBe(false);
    expect([hasOpenQuestion(ws({ answered: "sent" }), 7, "claude"), hasOpenQuestion(ws({}), 8, "claude"), hasOpenQuestion(ws({}, "pi"), 7, "claude"), hasOpenQuestion(null, 7, "claude")]).toEqual([false, false, false, false]);
  });

  it("is half answered once the user chose or wrote something", () => {
    const half = (state) => isHalfAnswered(panel("question", at(state)));
    expect([half({}), half({ option: null, draft: " " }), half({ option: 0, answered: "sent" })]).toEqual([false, false, false]);
    expect([half({ option: 0 }), half({ draft: "a" }), half({ isWriting: true }), half({ isTooLong: true })]).toEqual([true, true, true, true]);
  });
});
