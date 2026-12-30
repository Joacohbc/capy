// Runs in an isolated world of the page: the page can neither see nor change it.
function capy(action, target, text) {
  const MAX_TEXT = 20000;
  const MAX_ELEMENTS = 200;
  const USABLE = "a[href],button,input:not([type=hidden]),select,textarea,summary,[contenteditable=''],[contenteditable=true],[role=button],[role=link],[role=tab],[role=menuitem],[role=option],[role=checkbox],[role=switch],[role=combobox],[onclick]";
  const DIRECT = new Set(["date", "time", "datetime-local", "month", "week", "color", "range"]);
  const clip = (value, max) => {
    const line = String(value ?? "").replace(/\s+/g, " ").trim();
    return line.length > max ? `${line.slice(0, max)}…` : line;
  };
  const isVisible = (el) => {
    const box = el.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(el).visibility !== "hidden";
  };
  const all = (root, selector) => [...root.querySelectorAll("*")].flatMap((el) => [...(el.matches(selector) ? [el] : []), ...(el.shadowRoot ? all(el.shadowRoot, selector) : [])]);

  const find = () => {
    const number = /^\[?(\d+)\]?$/.exec(target)?.[1];
    if (number) {
      const el = globalThis.capyElements?.[number - 1];
      if (!el?.isConnected) throw new Error(`[${number}] is not on the page now: call web-read again`);
      return el;
    }
    let el;
    try {
      el = document.querySelector(target);
    } catch {
      throw new Error(`${target} is neither a number from web-read nor a CSS selector`);
    }
    if (!el) throw new Error(`nothing on the page matches ${target}`);
    return el;
  };

  /** The same number for an element while the page lasts, whatever part is read. */
  const numberOf = (el) => {
    const known = (globalThis.capyElements ??= []);
    globalThis.capyNumbers ??= new WeakMap();
    if (!capyNumbers.has(el)) capyNumbers.set(el, known.push(el));
    return capyNumbers.get(el);
  };

  const describe = (el) => {
    const kind = el.getAttribute("role") ?? (el.tagName === "INPUT" ? `input ${el.type}` : el.tagName.toLowerCase());
    const label = [el.getAttribute("aria-label"), el.labels?.[0]?.innerText, el.placeholder, el.tagName === "SELECT" ? "" : el.innerText, el.title, el.name].find((name) => name?.trim());
    const value = el.type === "password" ? (el.value ? "(hidden)" : "") : el.tagName === "SELECT" ? el.selectedOptions[0]?.label : /^(INPUT|TEXTAREA)$/.test(el.tagName) ? el.value : "";
    const marks = [el.checked && "checked", el.disabled && "disabled"].filter(Boolean);
    return [`[${numberOf(el)}] ${kind} "${clip(label, 80)}"`, value && `= "${clip(value, 80)}"`, el.tagName === "A" && `→ ${clip(el.getAttribute("href"), 200)}`, ...marks].filter(Boolean).join(" ");
  };

  const read = () => {
    const root = target ? find() : document.body;
    if (!root) return { text: "", elements: [] };
    const content = (root.innerText ?? root.textContent ?? "").replace(/\n{3,}/g, "\n\n").trim();
    const usable = all(root, USABLE).filter(isVisible);
    const elements = usable.slice(0, MAX_ELEMENTS).map(describe);
    if (usable.length > MAX_ELEMENTS) elements.push(`… and ${usable.length - MAX_ELEMENTS} more: pass a selector to read one part`);
    return { text: content.length > MAX_TEXT ? `${content.slice(0, MAX_TEXT)}\n… cut: pass a selector to read one part` : content, elements };
  };

  const show = (el) => {
    if (el.disabled) throw new Error(`${target} is disabled`);
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    if (!isVisible(el)) throw new Error(`${target} is not visible`);
  };

  const point = () => {
    const el = find();
    show(el);
    const box = el.getClientRects()[0] ?? el.getBoundingClientRect();
    const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    const hit = el.getRootNode().elementFromPoint(x, y);
    const isSame = !hit || el.contains(hit) || hit.contains(el) || hit.closest?.("label")?.control === el;
    if (!isSame) throw new Error(`${target} is covered by <${hit.tagName.toLowerCase()}> "${clip(hit.innerText, 60)}"`);
    return { x, y };
  };

  const changed = (el) => ["input", "change"].forEach((type) => el.dispatchEvent(new Event(type, { bubbles: true })));

  /** Leaves the field ready to replace its text, or fills it when it does not take keys. */
  const fill = () => {
    const el = find();
    show(el);
    if (el.tagName === "SELECT") {
      const option = [...el.options].find((o) => o.value === text || o.label.trim() === text.trim());
      if (!option) throw new Error(`no option «${clip(text, 60)}»; there are: ${clip([...el.options].map((o) => o.label.trim()).join(", "), 400)}`);
      el.value = option.value;
      changed(el);
      return { done: true };
    }
    if (el.tagName === "INPUT" && DIRECT.has(el.type)) {
      el.value = text;
      changed(el);
      return { done: true };
    }
    if (/^(checkbox|radio|file|button|submit|image|reset)$/.test(el.type ?? "") || !(el.isContentEditable || /^(INPUT|TEXTAREA)$/.test(el.tagName))) throw new Error(`${target} does not take text`);
    if (el.readOnly) throw new Error(`${target} is read-only`);
    el.focus();
    if (el.isContentEditable) getSelection().selectAllChildren(el);
    else el.select();
    return { done: false };
  };

  try {
    return { ok: { read, point, fill }[action]() };
  } catch (error) {
    return { error: error.message };
  }
}
