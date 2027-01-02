import { describe, expect, it } from "vitest";
import { agentsOf, groupFiles, readersOf } from "@/skills/skills.js";

const file = (kind, scope, name, description, path, readers = []) => ({ kind, scope, name, description, path, readers });

const revisar = file("skill", "space", "revisar", "Código para REVISAR", "/r/.agents/skills/revisar/SKILL.md", [
  { agent: "codex", folder: ".agents/skills" },
  { agent: "agy", folder: ".agents/skills" },
  { agent: "opencode", folder: ".agents/skills" },
]);
const pruebas = file("skill", "space", "pruebas", "Escribe pruebas", "/r/.claude/skills/pruebas/SKILL.md", [
  { agent: "claude", folder: ".claude/skills" },
  { agent: "opencode", folder: ".claude/skills" },
]);
const tester = file("agent", "space", "tester", "Corre pruebas", "/r/.agents/agents/tester.md", [
  { agent: "agy", folder: ".agents/agents" },
]);
const diario = file("skill", "user", "diario", "Notas del día", "/home/u/.agents/skills/diario/SKILL.md", [
  { agent: "codex", folder: ".agents/skills" },
  { agent: "agy", folder: ".agents/skills" },
  { agent: "opencode", folder: ".agents/skills" },
]);

describe("groupFiles", () => {
  it("without a query returns every file in its group, in the order it came", () => {
    expect(groupFiles([revisar, tester, pruebas], "")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [revisar, pruebas] },
      { id: "space-agent", kind: "agent", scope: "space", files: [tester] },
    ]);
  });

  it("matches query words in any order, without case or accents, in name or description together", () => {
    const analizar = file("agent", "space", "analizar", "Código limpio", "/r/.claude/agents/analizar.md", [
      { agent: "claude", folder: ".claude/agents" },
    ]);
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

  it("with an agent keeps only the files that agent reads and leaves out empty groups", () => {
    const soloCodex = file("skill", "space", "codex", "Solo Codex", "/r/.agents/skills/codex/SKILL.md", [
      { agent: "codex", folder: ".agents/skills" },
    ]);
    const soloClaude = file("agent", "space", "claude", "Solo Claude", "/r/.claude/agents/claude.md", [
      { agent: "claude", folder: ".claude/agents" },
    ]);
    expect(groupFiles([soloCodex, soloClaude], "", "codex")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [soloCodex] },
    ]);
  });

  it("combines the agent and the text query", () => {
    const claudePruebas = file("skill", "space", "pruebas", "Escribe pruebas", "/r/.claude/skills/pruebas/SKILL.md", [
      { agent: "claude", folder: ".claude/skills" },
    ]);
    const claudeOtro = file("skill", "space", "otro", "Otra tarea", "/r/.claude/skills/otro/SKILL.md", [
      { agent: "claude", folder: ".claude/skills" },
    ]);
    const codexPruebas = file("skill", "space", "pruebas-codex", "Escribe pruebas", "/r/.agents/skills/pruebas/SKILL.md", [
      { agent: "codex", folder: ".agents/skills" },
    ]);
    expect(groupFiles([claudePruebas, claudeOtro, codexPruebas], "pruebas", "claude")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [claudePruebas] },
    ]);
  });

  it("puts bundled skills and subagents together in a fifth group at the end, in the order they came", () => {
    const bundledSkill = file(
      "skill",
      "bundled",
      "incluida",
      "Habilidad incluida",
      "/home/u/.gemini/antigravity-cli/builtin/skills/incluida/SKILL.md",
      [{ agent: "agy", folder: ".gemini/antigravity-cli/builtin/skills" }],
    );
    const bundledAgent = file(
      "agent",
      "bundled",
      "incluido",
      "Agente incluido",
      "/home/u/.gemini/antigravity-cli/builtin/agents/incluido.md",
      [{ agent: "agy", folder: ".gemini/antigravity-cli/builtin/agents" }],
    );
    expect(groupFiles([bundledSkill, revisar, bundledAgent], "")).toEqual([
      { id: "space-skill", kind: "skill", scope: "space", files: [revisar] },
      { id: "bundled", scope: "bundled", files: [bundledSkill, bundledAgent] },
    ]);
  });
});

describe("readersOf", () => {
  it("groups folders by agent in the order of the readers, and returns [] without readers", () => {
    const compartida = file("skill", "space", "compartida", "Compartida", "/r/.claude/skills/compartida/SKILL.md", [
      { agent: "claude", folder: ".claude/skills" },
      { agent: "opencode", folder: ".agents/skills" },
      { agent: "opencode", folder: ".claude/skills" },
    ]);
    expect(readersOf(compartida)).toEqual([
      { agent: "claude", folders: [".claude/skills"] },
      { agent: "opencode", folders: [".agents/skills", ".claude/skills"] },
    ]);
    const sinLectores = { kind: "skill", scope: "space", name: "suelta", description: "Sin lectores", path: "/r/.agents/skills/suelta/SKILL.md" };
    expect(readersOf(sinLectores)).toEqual([]);
  });
});

describe("agentsOf", () => {
  it("returns the agents that read at least one file, in the order of the catalogue", () => {
    const deOpenCode = file("skill", "space", "de-opencode", "De OpenCode", "/r/.claude/skills/de-opencode/SKILL.md", [
      { agent: "opencode", folder: ".claude/skills" },
    ]);
    const deClaude = file("agent", "space", "de-claude", "De Claude", "/r/.claude/agents/de-claude.md", [
      { agent: "claude", folder: ".claude/agents" },
    ]);
    expect(agentsOf([deOpenCode, deClaude])).toEqual(["claude", "opencode"]);
  });
});
