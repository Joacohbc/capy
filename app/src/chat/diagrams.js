// The diagrams of the messages, drawn one after another in one frame that cannot use the network.

import { mermaidConfig } from "@/viewers/markdown.js";
import { themeTokens } from "@/viewers/drawing.js";
import { loadsNothing, openDiagramFrame } from "@/viewers/offline.js";

const MAX_KEPT = 50;
const kept = new Map();
let queue = Promise.resolve();
let waiting = 0;
let frame = null;
let frameLook = "";
let sequence = 0;

const closeFrame = () => {
  frame?.close();
  frame = null;
};

async function drawNow(source, config, look) {
  if (frameLook !== look) closeFrame();
  frame ??= await openDiagramFrame(config);
  frameLook = look;
  const svg = await frame.draw(`capy-chat-mmd-${++sequence}`, source);
  if (!loadsNothing(svg)) throw new Error("the diagram could load something");
  return svg;
}

/** The drawing of a Mermaid text, as SVG. Fails if it is not valid or it could use the network. */
export function drawDiagram(source) {
  const config = mermaidConfig(themeTokens(), document.documentElement.dataset.light === "1");
  const look = JSON.stringify(config);
  const key = `${look}\n${source}`;
  if (kept.has(key)) return kept.get(key);
  waiting++;
  const drawn = queue.then(() => drawNow(source, config, look));
  queue = drawn
    .catch(() => {
      kept.delete(key);
      // One that took too long can still be busy.
      closeFrame();
    })
    .then(() => {
      if (--waiting === 0) closeFrame();
    });
  kept.set(key, drawn);
  if (kept.size > MAX_KEPT) kept.delete(kept.keys().next().value);
  return drawn;
}
