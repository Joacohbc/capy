import { fileURLToPath } from "node:url";
import { resolve as resolvePath, sep } from "node:path";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

const fromRoot = (path) => fileURLToPath(new URL(path, import.meta.url));

const capynoteEditorSrc = fromRoot("../../capynote/packages/editor/src");
const capynoteCoreWasmEntry = fromRoot("../../capynote/packages/core-wasm/index.js");

const posix = (path) => path.split(sep).join("/");

/** Resolves the linked capynote packages and keeps their internal `@/` imports inside the package. */
function capynotePackages() {
  const editorRoot = `${posix(capynoteEditorSrc)}/`;
  const appSrc = fromRoot("./src");
  return {
    name: "capynote-packages",
    enforce: "pre",
    resolveId(source, importer) {
      if (source === "capynote-editor") return resolvePath(capynoteEditorSrc, "index.js");
      if (source === "capynote-core-wasm") return capynoteCoreWasmEntry;
      if (source.startsWith("@/")) {
        const fromEditor = importer && posix(importer).startsWith(editorRoot);
        return resolvePath(fromEditor ? capynoteEditorSrc : appSrc, source.slice(2));
      }
      return null;
    },
  };
}

export default defineConfig({
  plugins: [capynotePackages(), svelte()],
  resolve: {
    dedupe: ["svelte"],
    conditions: ["browser"],
    alias: {
      "@assets/": fromRoot("../assets/"),
      "@plugins/": fromRoot("../plugins/"),
    },
  },
  server: {
    fs: {
      allow: [fromRoot(".."), fromRoot("../../capynote")],
    },
  },
  clearScreen: false,
  build: { target: "es2022", outDir: "dist", emptyOutDir: true, chunkSizeWarningLimit: 800 },
});
