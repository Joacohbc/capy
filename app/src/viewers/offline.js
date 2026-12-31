// Showing a document that must not use the network, like the context an agent gives with its
// question: the agent may not have it, and an address can carry what it read.

const FRAME_TIME_MS = 15_000;

/** What the agents of a Space wrote in its memory, which the user opens as any other file. */
export const isSharedMemory = (path) => path.includes("/capy/space-memory/");

/** The remote images of a document, as links. */
export function linkRemoteImages(root) {
  for (const img of root.querySelectorAll("img[data-src]")) {
    if (!/^https?:/i.test(img.dataset.src)) continue;
    const link = document.createElement("a");
    link.href = img.dataset.src;
    link.textContent = img.alt || img.dataset.src;
    // An image inside a link already leads somewhere.
    img.replaceWith(img.closest("a") ? link.textContent : link);
  }
}

/**
 * Mermaid in a frame of its own, whose policy (`diagram.html`) blocks the network. It changes the
 * text of a diagram in many ways and loads things while it draws, so no check of that text is enough.
 */
export async function openDiagramFrame(config) {
  const frame = document.createElement("iframe");
  // It needs a size to measure the labels, so it cannot be hidden with `display`.
  frame.style.cssText = "position:fixed;left:0;top:0;width:1200px;height:800px;border:0;visibility:hidden;pointer-events:none;z-index:-1";
  frame.tabIndex = -1;
  frame.setAttribute("aria-hidden", "true");
  frame.src = "/diagram.html";
  const inTime = (work) => {
    let timer;
    const late = new Promise((_, reject) => (timer = setTimeout(() => reject(new Error("the diagram took too long")), FRAME_TIME_MS)));
    return Promise.race([work, late]).finally(() => clearTimeout(timer));
  };
  const isLoaded = new Promise((resolve) => (frame.onload = resolve));
  document.body.append(frame);
  const close = () => frame.remove();
  try {
    await inTime(isLoaded);
  } catch (e) {
    close();
    throw e;
  }
  return { draw: (id, source) => inTime(frame.contentWindow.drawDiagram(id, source, config)), close };
}

const DRAWN = new Set(
  ("svg g path rect circle ellipse line polygon polyline text tspan textpath title desc defs marker lineargradient radialgradient stop clippath mask pattern symbol use style a switch " +
    "filter fegaussianblur feoffset feblend feflood fecomposite femerge femergenode fecolormatrix fedropshadow femorphology feturbulence fecomponenttransfer fefunca fefuncr fefuncg fefuncb " +
    "foreignobject div span p br hr b i u s em strong small sub sup code pre ul ol li table thead tbody tr th td h1 h2 h3 h4 h5 h6").split(" "),
);
const LOADS = /\\|@import|(image-set|cross-fade|image|src|element|paint)\s*\(|url\(\s*(?!["']?#)/i;

/**
 * Whether a finished drawing loads nothing when it is shown. Nobody changes it after this, and
 * here it is parsed as the page will do, but without loading anything.
 */
export function loadsNothing(svg) {
  const { content } = Object.assign(document.createElement("template"), { innerHTML: svg });
  return [...content.querySelectorAll("*")].every((element) => {
    const tag = element.localName.toLowerCase();
    if (!DRAWN.has(tag) || (tag === "style" && LOADS.test(element.textContent))) return false;
    return [...element.attributes].every(({ name, value }) => {
      if (/^(xlink:)?href$/i.test(name)) return tag === "a" || value.startsWith("#");
      return !/^(src|srcset|background|data|poster)$/i.test(name) && !LOADS.test(value);
    });
  });
}
