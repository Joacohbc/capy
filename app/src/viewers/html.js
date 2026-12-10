// HTML preview (D46): the file's own markup, shown in an `<iframe sandbox="">` (no scripts, opaque origin,
// no popups, no forms) behind a CSP that blocks every network load. Untrusted repositories cannot reach capy,
// the network or the user's session through it; pages that build themselves with JavaScript stay blank.

export const MAX_HTML_PREVIEW_BYTES = 2 * 1024 * 1024;

/** Inline styles and embedded images/fonts only: nothing is fetched, so opening a file never phones home. */
export const PREVIEW_CSP = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; media-src data:; form-action 'none'";

/**
 * The `srcdoc` for a file, rebuilt through an inert parse (DOMParser runs no script) instead of matched with
 * regexes, which entities and quoted `>` slip past. Removed: every `<meta http-equiv>` (refresh would navigate
 * the frame, a CSP of the file is pointless), every `<base>` and `<link>` (no prefetch, no stylesheet fetch) and
 * every `target`/`formtarget`, so links fall back to our `<base target="_blank">`, which the sandbox refuses: the
 * preview never navigates. Our CSP goes first in `<head>`, before any markup of the file.
 */
export function previewDocument(source, parser = new DOMParser()) {
  const doc = parser.parseFromString(String(source ?? ""), "text/html");
  for (const el of doc.querySelectorAll("meta[http-equiv], base, link")) el.remove();
  for (const el of doc.querySelectorAll("[target], [formtarget]")) {
    el.removeAttribute("target");
    el.removeAttribute("formtarget");
  }
  const csp = doc.createElement("meta");
  csp.setAttribute("http-equiv", "Content-Security-Policy");
  csp.setAttribute("content", PREVIEW_CSP);
  const base = doc.createElement("base");
  base.setAttribute("target", "_blank");
  doc.head.prepend(csp, base);
  return `<!doctype html>${doc.documentElement.outerHTML}`;
}
