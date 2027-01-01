import { describe, expect, it } from "vitest";
import { groupFiles } from "@/skills/skills.js";

const file = (kind, scope, name, description, path) => ({ kind, scope, name, description, path });

const revisar = file("skill", "space", "revisar", "Código para REVISAR", "/r/.agents/skills/revisar/SKILL.md");
const pruebas = file("skill", "space", "pruebas", "Escribe pruebas", "/r/.claude/skills/pruebas/SKILL.md");
const tester = file("agent", "space", "tester", "Corre pruebas", "/r/.agents/agents/tester.md");
const diario = file("skill", "user", "diario", "Notas del día", "/home/u/.agents/skills/diario/SKILL.md");

describe("groupFiles", () => {
  it("without a query returns every file in its group, in the order it came", () => {
    expect(groupFiles([revisar, tester, pruebas], "")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [revisar, pruebas] },
      { id: "space-agent", kind: "agent", scope: "space", files: [tester] },
    ]);
  });

  it("matches query words in any order, without case or accents, in name or description together", () => {
    const analizar = file("agent", "space", "analizar", "Código limpio", "/r/.claude/agents/analizar.md");
    expect(groupFiles([pruebas, revisar, analizar, diario], "revisar codigo")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [revisar] },
    ]);
    expect(groupFiles([pruebas, revisar, analizar, diario], "analizar codigo")).toEqual([
      { id: "space-agent", kind: "agent", scope: "space", files: [analizar] },
    ]);
  });

  it("leaves out a group without results and finds nothing for a missing word", () => {
    expect(groupFiles([revisar, tester, diario], "revisar")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [revisar] },
    ]);
    expect(groupFiles([revisar, tester, diario], "inexistente")).toEqual([]);
    expect(groupFiles([revisar, tester, diario], "revisar inexistente")).toEqual([]);
  });
});
