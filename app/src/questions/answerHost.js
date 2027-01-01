// The host of the note editor when it writes the answer to a question: no file, no history, only
// Markdown. The draft lives with the panel.

import { hydrateDocJson, initCore, open, pack, parseMarkdownToBlocks, serializeDocJson, serializeToMarkdown } from "carpinote-editor";
import { readText, writeText } from "@/lib/clipboard.js";
import { openLink } from "@/lib/links.js";
import { getLang, t } from "@/lib/i18n.js";

/** The editor's draft → Markdown. */
export const markdownOf = (snapshot) => serializeToMarkdown(hydrateDocJson(JSON.parse(snapshot).docJson));

/** Markdown → the note the editor opens. */
export function noteOf(markdown) {
  const docJson = serializeDocJson({ title: "", blocks: parseMarkdownToBlocks(markdown) });
  return pack({ markdown, docJson, meta: "{}", title: "", sourceVersion: 3, clockMs: 0, assets: [] });
}

export function createAnswerHost({ draft, onDraft, onNotice }) {
  let isSaving = false;
  const noImages = () => t("La respuesta no puede llevar imágenes");
  const refuse = async () => {
    throw new Error(noImages());
  };
  return {
    bytes: {
      // Always a note, never a new one: the editor takes the keyboard for a new one, and the user may
      // be typing in the terminal.
      openFile: async () => {
        await initCore();
        return { path: "answer.carpi", bytes: noteOf(draft) };
      },
      saveFile: async ({ bytes }) => {
        onDraft(open(bytes).markdown);
        return { path: "answer.carpi" };
      },
      stageAsset: refuse,
      readAsset: refuse,
      pickFile: async () => {
        onNotice(noImages());
        return [];
      },
    },
    drafts: {
      read: async () => null,
      // Saving clears the draft; the panel still needs it until the answer is sent.
      write: async (snapshot) => {
        if (snapshot) onDraft(markdownOf(snapshot));
      },
    },
    system: {
      clipboard: { readText, writeText },
      t,
      lang: getLang(),
      // The editor would say that a note was saved.
      notice: (message) => !isSaving && onNotice(String(message)),
      openUrl: openLink,
    },
    features: { history: false, clipboardImage: false },
    /** Runs `save` of the editor, which gives the last edits to `onDraft`. */
    async flush(save) {
      isSaving = true;
      try {
        await save();
      } finally {
        isSaving = false;
      }
    },
  };
}
