import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import en from "@/lib/locales/en.js";
import { getLang, resolveLang, setLang, t, tn } from "@/lib/i18n.js";

const SRC = join(import.meta.dirname, "..");

function sources(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.(svelte|js)$/.test(name) && !name.includes(".test.") ? [path] : [];
  });
}

/** Every literal passed to t()/tn(), decoded the way JS would. */
function usedKeys() {
  const keys = new Map();
  const literal = /"((?:[^"\\]|\\.)*)"/y;
  for (const file of sources(SRC)) {
    const text = readFileSync(file, "utf8");
    for (const call of text.matchAll(/\btn?\(/g)) {
      let at = call.index + call[0].length;
      const isPlural = call[0].startsWith("tn");
      if (isPlural) at = text.indexOf(",", at) + 1;
      for (let n = 0; n < (isPlural ? 2 : 1); n++) {
        while (text[at] === " ") at++;
        literal.lastIndex = at;
        const m = literal.exec(text);
        if (!m) break;
        keys.set(JSON.parse(`"${m[1]}"`), file.slice(SRC.length + 1));
        at = literal.lastIndex;
        while (text[at] === " " || text[at] === ",") at++;
      }
    }
  }
  return keys;
}

describe("i18n", () => {
  afterEach(() => setLang("es"));

  it("has an English text for every Spanish string the UI translates", () => {
    const missing = [...usedKeys()].filter(([key]) => !(key in en)).map(([key, file]) => `${file}: ${key}`);
    expect(missing).toEqual([]);
  });

  it("translates the capynote editor strings routed through CapyHost", () => {
    setLang("en");
    for (const key of [
      "No se pudo actualizar el historial",
      "Guardar sin historial",
      "La nota cambió en el disco",
      "El borrador corresponde a otra versión de la nota.",
      "Restaurar borrador",
      "Descartar borrador",
      "ya se está guardando",
      "la nota todavía se está cargando",
      "la nota está en solo lectura",
      "la nota no está lista para guardar",
      "Soltar",
      "Este video no se puede reproducir en {webview}.",
      "Este audio no se puede reproducir en {webview}.",
      "Este video puede fallar en {webview} porque faltan códecs en el sistema.",
      "Este audio puede fallar en {webview} porque faltan códecs en el sistema.",
    ]) {
      expect(t(key)).not.toBe(key);
    }
  });

  it("keeps the same placeholders in both languages", () => {
    const names = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");
    const wrong = Object.entries(en).filter(([es, text]) => names(es) !== names(text)).map(([es]) => es);
    expect(wrong).toEqual([]);
  });

  it("follows the system language unless one is chosen", () => {
    expect(resolveLang(null, "es-UY")).toBe("es");
    expect(resolveLang(null, "en-US")).toBe("en");
    expect(resolveLang(null, "de-DE")).toBe("en");
    expect(resolveLang("es", "en-US")).toBe("es");
    expect(resolveLang("fr", "es-AR")).toBe("es");
  });

  it("translates and fills placeholders", () => {
    expect(t("Cerrar panel")).toBe("Cerrar panel");
    setLang("en");
    expect(getLang()).toBe("en");
    expect(t("Cerrar panel")).toBe("Close panel");
    expect(t("¿Mover «{name}» a la papelera?", { name: "a.txt" })).toBe("Move “a.txt” to the trash?");
    expect(tn(1, "{n} agente", "{n} agentes")).toBe("1 agent");
    expect(tn(3, "{n} agente", "{n} agentes")).toBe("3 agents");
    expect(t("texto sin traducir")).toBe("texto sin traducir");
  });

  it("calls tn() with the count first, never a literal", () => {
    // tn("{n} x", "{n} xs", count) passes a number as the key: t() throws while rendering and
    // Svelte leaves the view half-updated (the Compare tab stayed on «Cargando…»).
    const misuse = sources(SRC).flatMap((file) =>
      [...readFileSync(file, "utf8").matchAll(/\btn\(\s*["'`]/g)].map(() => file.slice(SRC.length + 1)),
    );
    expect(misuse).toEqual([]);
  });

  it("formats a count even when tn() gets a non-string message", () => {
    expect(() => t(3, { n: 3 })).not.toThrow();
  });
});
