import { fileURLToPath } from "node:url";
import { resolve as resolvePath, sep } from "node:path";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { excalidrawOffline } from "carpinote-editor/vite";

const fromRoot = (path) => fileURLToPath(new URL(path, import.meta.url));

const carpinoteEditorSrc = fromRoot("../../capynote/packages/editor/src");
const carpinoteCoreWasmEntry = fromRoot("../../capynote/packages/core-wasm/index.ts");

const posix = (path) => path.split(sep).join("/");

/** Resolves the linked carpinote packages and keeps their internal `@/` imports inside the package. */
function carpinotePackages() {
  const editorRoot = `${posix(carpinoteEditorSrc)}/`;
  const appSrc = fromRoot("./src");
  return {
    name: "carpinote-packages",
    enforce: "pre",
    resolveId(source, importer) {
      if (source === "carpinote-editor") return resolvePath(carpinoteEditorSrc, "index.ts");
      if (source === "carpinote-editor/mermaid") return resolvePath(carpinoteEditorSrc, "mermaid/index.ts");
      if (source === "carpinote-core-wasm") return carpinoteCoreWasmEntry;
      if (source.startsWith("@/")) {
        const fromEditor = importer && posix(importer).startsWith(editorRoot);
        return resolvePath(fromEditor ? carpinoteEditorSrc : appSrc, source.slice(2));
      }
      return null;
    },
  };
}

export default defineConfig({
  plugins: [carpinotePackages(), excalidrawOffline(), svelte()],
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
  build: { target: "es2022", outDir: "dist", emptyOutDir: true, chunkSizeWarningLimit: 800, rollupOptions: { input: [fromRoot("./index.html"), fromRoot("./diagram.html")] } },
});
