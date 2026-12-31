// The page of `diagram.html`, a frame that cannot use the network (`offline.js`).

import mermaid from "mermaid";
import "@fontsource-variable/inter/wght.css";
import "@/theme.css";

window.drawDiagram = async (id, source, config) => {
  mermaid.initialize(config);
  // Mermaid measures the labels, so the font has to be there.
  await document.fonts.load(`13px ${config.themeVariables.fontFamily}`).catch(() => {});
  return (await mermaid.render(id, source)).svg;
};
