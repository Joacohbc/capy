// Runs inside every board, before its own code. Not a module of capy: it is read as text.
{
  // `bridge.js` hears it.
  const send = (message) => document.dispatchEvent(new CustomEvent("capy", { detail: JSON.stringify(message) }));
  const report = (what) => send({ type: "error", text: String(what).slice(0, 500) });
  // Lines of the page that are not of the agent.
  const before = 0 /* capy:before */;
  // Its address changes with its own links.
  const page = location.href;
  const place = ({ filename, lineno }) => {
    const line = filename === page ? lineno - before : lineno;
    return line > 0 ? ` (line ${line})` : "";
  };
  addEventListener("error", (e) => report(e.message ? `${e.message}${place(e)}` : `could not load ${e.target?.tagName?.toLowerCase() ?? "something"}`), true);
  addEventListener("unhandledrejection", (e) => report(e.reason?.stack ? `${e.reason}` : e.reason));
  // What a page writes never fails, whatever it is.
  const textOf = (part) => {
    try {
      return typeof part === "object" && part && !(part instanceof Error) ? (JSON.stringify(part) ?? "") : String(part);
    } catch {
      return Object.prototype.toString.call(part);
    }
  };
  const write = console.error;
  console.error = (...parts) => {
    write.apply(console, parts);
    report(parts.map(textOf).join(" "));
  };

  const make = (tag, attributes = {}, ...children) => {
    const el = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) el.setAttribute(name, value);
    el.append(...children);
    return el;
  };
  const titled = (el) => {
    const label = el.getAttribute("label");
    if (label) el.prepend(make("header", {}, make("strong", {}, label)));
  };
  /** An element of light DOM, so the styles and scripts of the board reach what is inside. */
  const define = (tag, { watch = [], setup, update = () => {} }) =>
    customElements.define(tag, class extends HTMLElement {
      static observedAttributes = watch;
      #isReady = false;
      connectedCallback() {
        if (this.#isReady) return;
        this.#isReady = true;
        setup(this);
        update(this);
      }
      attributeChangedCallback() {
        if (this.#isReady) update(this);
      }
    });
  window.capy = Object.freeze({ send, make, titled, define, sections: (el) => [...el.children].filter((child) => child.localName === "section"), text: Object.freeze(/* capy:text */ {}) });
}
