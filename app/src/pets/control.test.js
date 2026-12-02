import { describe, expect, it } from "vitest";
import { EMOTES, findPet, handlePetRequest, MAX_SAY } from "@/pets/control.js";
import { linkPet, parsePets, serializePets } from "@/pets/instances.js";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const kindName = (kind) => ({ "pets/capybara": "Capybara", "pets/cat-black": "Black cat" })[kind] ?? kind;
const PETS = [
  { id: "a", kind: "pets/capybara", name: "Lola", x: 0, y: 0, link: null },
  { id: "b", kind: "pets/cat-black", name: null, x: 0, y: 0, link: { host: null, sessionId: 7 } },
  { id: "c", kind: "pets/cat-black", name: null, x: 0, y: 0, link: null },
];

describe("capy pet requests", () => {
  it("finds the pet by id, by name, by the terminal it follows, or the only one", () => {
    expect(findPet(PETS, kindName, { pet: "c" }).pet.id).toBe("c");
    expect(findPet(PETS, kindName, { pet: "lola" }).pet.id).toBe("a");
    expect(findPet(PETS, kindName, { pet: "Black cat" }).error).toMatch(/several/);
    expect(findPet(PETS, kindName, { pet: "Nope" }).error).toMatch(/no pet/);
    expect(findPet(PETS, kindName, { session: 7 }).pet.id).toBe("b");
    expect(findPet(PETS, kindName, { session: 8 }).error).toMatch(/--pet/);
    expect(findPet([PETS[0]], kindName, {}).pet.id).toBe("a");
    expect(findPet([], kindName, {}).error).toMatch(/no pets/);
  });

  it("lists the pets, marking the one that follows this terminal", () => {
    const { reply } = handlePetRequest(PETS, kindName, { action: "list", session: 7 });
    expect(reply.ok).toBe(true);
    expect(reply.pets.map((p) => [p.name, p.linked])).toEqual([["Lola", false], ["Black cat", true], ["Black cat", false]]);
  });

  it("makes a pet say a cleaned, capped text or show an emote", () => {
    const said = handlePetRequest(PETS, kindName, { action: "say", text: "hi\u0007 <b>there</b>\n", pet: "Lola" });
    expect(said.effect).toEqual({ id: "a", say: "hi <b>there</b>" });
    expect(handlePetRequest(PETS, kindName, { action: "say", text: "x".repeat(400), pet: "a" }).effect.say).toHaveLength(MAX_SAY);
    expect(handlePetRequest(PETS, kindName, { action: "say", text: " ", pet: "a" }).reply.ok).toBe(false);
    expect(handlePetRequest(PETS, kindName, { action: "emote", emote: "jump", session: 7 }).effect).toEqual({ id: "b", emote: "jump" });
    expect(handlePetRequest(PETS, kindName, { action: "emote", emote: "explode", pet: "a" }).reply.ok).toBe(false);
    expect(handlePetRequest(PETS, kindName, { action: "rm", pet: "a" }).reply.ok).toBe(false);
  });

  it("links a pet to the terminal it runs in, one pet per terminal", () => {
    const { pets, reply } = handlePetRequest(PETS, kindName, { action: "link", pet: "Lola", session: 7 });
    expect(reply.ok).toBe(true);
    expect(pets.find((p) => p.id === "a").link).toEqual({ host: null, sessionId: 7, panelId: null });
    expect(pets.find((p) => p.id === "b").link).toBeNull();
    expect(handlePetRequest(PETS, kindName, { action: "link", pet: "Lola" }).reply.ok).toBe(false);
    const off = handlePetRequest(PETS, kindName, { action: "unlink", session: 7 });
    expect(off.pets.find((p) => p.id === "b").link).toBeNull();
  });

  it("never unlinks a pet from another terminal", () => {
    const other = handlePetRequest([PETS[1]], kindName, { action: "unlink", session: 8 });
    expect([other.reply.ok, other.pets]).toEqual([false, undefined]);
  });

  it("still finds the linked pet after its terminal gets a new session id", () => {
    const pets = linkPet(PETS, "a", { host: null, sessionId: 3, panelId: "p1" });
    expect(findPet(pets, kindName, { session: 99, panelId: "p1" }).pet.id).toBe("a");
    expect(handlePetRequest(pets, kindName, { action: "list", session: 99, panelId: "p1" }).reply.pets.find((p) => p.linked).id).toBe("a");
    const linked = handlePetRequest(PETS, kindName, { action: "link", pet: "c", session: 5, panelId: "p2" });
    expect(linked.pets.find((p) => p.id === "c").link).toEqual({ host: null, sessionId: 5, panelId: "p2" });
  });

  it("keeps a pet's link in pets.json and drops broken ones", () => {
    const back = parsePets(serializePets(linkPet(PETS, "a", { host: "srv", sessionId: 3 })));
    expect(back.find((p) => p.id === "a").link).toEqual({ host: "srv", sessionId: 3, panelId: null });
    expect(parsePets(JSON.stringify([{ id: "x", kind: "k", link: { sessionId: -1 } }]))[0].link).toBeNull();
    expect(parsePets(JSON.stringify([{ id: "x", kind: "k" }]))[0].link).toBeNull();
  });

  it("offers the same emotes and text cap as the CLI (capy_core::petctl)", () => {
    const rust = readFileSync(join(import.meta.dirname, "../../../crates/capy-core/src/petctl.rs"), "utf8");
    const list = rust.match(/pub const EMOTES: &\[&str\] = &\[([^\]]*)\]/)[1].match(/"([^"]+)"/g).map((s) => s.slice(1, -1));
    expect(EMOTES).toEqual(list);
    expect(Number(rust.match(/pub const MAX_SAY: usize = (\d+);/)[1])).toBe(MAX_SAY);
  });
});
