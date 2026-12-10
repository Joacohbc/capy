// Which viewer opens a path. Anything else goes to the text editor.

import { hasFeature } from "@/lib/platform.js";

const EXT = {
  image: ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif", "svg"],
  pdf: ["pdf"],
  csv: ["csv", "tsv"],
  markdown: ["md", "markdown", "mdx"],
  note: ["capynote", "hnote"],
};

export const extensionOf = (path) => {
  const name = path.split("/").pop() ?? "";
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
};

export function viewerFor(path) {
  const ext = extensionOf(path);
  for (const [kind, list] of Object.entries(EXT)) {
    // Notes need the desktop (`capy-web` does not serve them): leave the file to the editor.
    if (kind === "note" && !hasFeature("notes")) continue;
    if (list.includes(ext)) return kind;
  }
  return null;
}

/** Files that open in the editor but have a viewer next to it ("Vista previa"): HTML and JSON are edited too often to leave the editor. */
const PREVIEW_ONLY = { html: ["html", "htm", "xhtml"], json: ["json", "geojson", "webmanifest"] };

/** The viewer "Vista previa" opens for a path: its default viewer, or a preview-only one. */
export function previewFor(path) {
  const ext = extensionOf(path);
  return viewerFor(path) ?? Object.entries(PREVIEW_ONLY).find(([, list]) => list.includes(ext))?.[0] ?? null;
}

/** Viewers able to show a file the editor refused as binary. */
export const binaryViewer = (path) => (["image", "pdf"].includes(viewerFor(path)) ? viewerFor(path) : null);

export const MIME = { svg: "image/svg+xml", png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", bmp: "image/bmp", ico: "image/x-icon", avif: "image/avif", pdf: "application/pdf", mp4: "video/mp4", m4v: "video/mp4", webm: "video/webm", mov: "video/quicktime", ogv: "video/ogg", mp3: "audio/mpeg", ogg: "audio/ogg", oga: "audio/ogg", opus: "audio/ogg", wav: "audio/wav", m4a: "audio/mp4", flac: "audio/flac", aac: "audio/aac" };
