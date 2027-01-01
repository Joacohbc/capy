// Ctrl+click (or Ctrl+Enter) anywhere asks the next open to use a new tab; a plain click reuses the
// current one. Recorded at capture time so no component has to forward the event.

const INTENT_MS = 1500;

export function newTabIntent(now = () => performance.now()) {
  let last = { ctrl: false, at: 0 };
  const drop = () => (last = { ctrl: false, at: 0 });
  return {
    record(e) {
      if (e.type === "keydown" && e.key !== "Enter") return;
      last = { ctrl: e.ctrlKey || e.metaKey, at: now() };
    },
    take() {
      const wants = last.ctrl && now() - last.at < INTENT_MS;
      drop();
      return wants;
    },
    drop,
  };
}
