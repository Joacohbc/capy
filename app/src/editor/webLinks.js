// Web addresses written in a file: underlined, and opened with Ctrl+click.

import { Decoration, EditorView, ViewPlugin } from "@codemirror/view";
import { urlsInText } from "@/lib/webUrl.js";

/** What ends an address in a text (see `urlsInText`). */
const URL_END = /[\s<>"'`]/;

/** The addresses in `ranges` of a document, as `{ from, to, uri }`; not one that its range cuts: it would be another address. */
export const linksIn = (doc, ranges) =>
  ranges.flatMap(({ from, to }) => {
    const text = doc.sliceString(from, to);
    const startsWhole = from === doc.lineAt(from).from || URL_END.test(doc.sliceString(from - 1, from));
    const endsWhole = to === doc.lineAt(to).to;
    // Where the rest of an address that began before the range is over.
    const first = startsWhole ? 0 : text.search(URL_END);
    return urlsInText(text)
      .filter((link) => first >= 0 && link.from >= first && (endsWhole || URL_END.test(text.slice(link.to))))
      .map((link) => ({ from: from + link.from, to: from + link.to, uri: link.uri }));
  });

export function webLinks(title, onOpen) {
  const mark = Decoration.mark({ class: "cm-webLink", attributes: { title } });
  const shown = ViewPlugin.fromClass(
    class {
      constructor(view) {
        this.read(view);
      }
      read(view) {
        this.links = linksIn(view.state.doc, view.visibleRanges);
        this.decorations = Decoration.set(this.links.map(({ from, to }) => mark.range(from, to)));
      }
      update(update) {
        if (update.docChanged || update.viewportChanged) this.read(update.view);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );
  const click = EditorView.domEventHandlers({
    mousedown(event, view) {
      if (!(event.ctrlKey || event.metaKey) || event.button !== 0) return false;
      // The text under the pointer: the nearest position would also take half a character around it.
      const text = event.target.closest?.(".cm-webLink");
      const at = text ? view.posAtDOM(text) : -1;
      const link = view.plugin(shown)?.links.find(({ from, to }) => at >= from && at < to);
      if (!link) return false;
      event.preventDefault();
      onOpen(link.uri);
      return true;
    },
  });
  return [shown, click];
}
