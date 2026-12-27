// Live typing from a phone keyboard. Those keyboards compose whole words, rewrite them
// (suggestions, autocorrection) and often send no usable keydown, so the hidden textarea keeps
// the text being typed and every change is sent as the difference with what the shell already got.

/** Invisible characters before the text: deleting one is a Backspace with nothing typed. */
const PAD_CHAR = "\u200b";
export const PAD = PAD_CHAR.repeat(24);
const MIN_PAD = 8;
const MAX_KEPT = 1000;

const segmenter = globalThis.Intl?.Segmenter ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;
const graphemes = (text) => (segmenter ? Array.from(segmenter.segment(text), (s) => s.segment) : Array.from(text));

/** iOS «smart punctuation» rewrites `--` and quotes, which breaks commands: undo it. */
const plain = (text) => text.replaceAll("—", "--").replace(/[‘’]/g, "'").replace(/[“”]/g, '"');

export class LiveInput {
  #text = [];
  #pad = PAD.length;

  /** What to send so the shell matches the textarea: characters to erase, then text to type. */
  sync(value) {
    // The caret can land inside the padding (a cursor gesture), so it never counts as text.
    const pad = value.split(PAD_CHAR).length - 1;
    const next = graphemes(plain(value.replaceAll(PAD_CHAR, "")));
    let same = 0;
    while (same < next.length && same < this.#text.length && next[same] === this.#text[same]) same++;
    let erase = this.#text.length - same;
    const lost = this.#pad - pad;
    // Backspace with nothing typed; a bigger loss is a whole selection, deleted in one stroke.
    if (!next.length && !this.#text.length && lost > 0) erase = lost < MIN_PAD ? lost : 1;
    this.#text = next;
    this.#pad = pad;
    return { erase, insert: next.slice(same).join("") };
  }

  /** Whether the textarea should start over (never while composing: it would cancel the word). */
  get stale() {
    return this.#pad < MIN_PAD || this.#text.length > MAX_KEPT;
  }

  /** Forgets the typed text; returns the value the textarea must take. */
  reset() {
    this.#text = [];
    this.#pad = PAD.length;
    return PAD;
  }
}
