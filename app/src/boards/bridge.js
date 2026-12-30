// Runs beside every board in a world of its own, which the code of the board cannot reach: the only
// way to capy. It lets through short texts, and few of them, so what a board sends costs time of its
// own process and never of capy's window. `capy_core::control::board` checks them again.
{
  const MAX_LENGTH = 8 * 1024;
  const MAX_PER_SECOND = 200;
  const { capy } = window.webkit.messageHandlers;
  let since = 0;
  let count = 0;
  let isOver = false;
  document.addEventListener("capy", ({ detail }) => {
    if (isOver || typeof detail !== "string") return;
    const now = performance.now();
    if (now - since >= 1000) [since, count] = [now, 0];
    isOver = ++count > MAX_PER_SECOND || detail.length > MAX_LENGTH;
    capy.postMessage(isOver ? "flood" : detail);
  });
}
