import { t } from "@/lib/i18n.js";

export const SCAN_EVERY_MS = 150;
const MAX_CAPTURE_SIDE = 640;

function cameraErrorText(error) {
  if (error?.name === "NotAllowedError") return t("No hay permiso para usar la cámara. Actívalo en el navegador o pega el token.");
  if (error?.name === "NotFoundError") return t("No se encontró una cámara.");
  return t("No se pudo abrir la cámara.");
}

/** Pure scanner: asks for a camera, grabs pictures and decodes them until onText accepts one. */
export function createScanner({ video, getCamera, grab, decode, onText, onError }) {
  let stream = null;
  let timer = null;
  let stopped = false;
  let lastText = null;

  function stopTracks() {
    if (!stream) return;
    for (const track of stream.getTracks?.() ?? []) track.stop?.();
    stream = null;
    if (video) {
      try {
        video.srcObject = null;
      } catch {}
    }
  }

  function stop() {
    if (stopped) return;
    stopped = true;
    clearTimeout(timer);
    stopTracks();
  }

  function scan() {
    if (stopped) return;
    let frame;
    try {
      frame = grab();
    } catch {
      return;
    }
    if (!frame) return;
    let text;
    try {
      text = decode(frame);
    } catch {
      return;
    }
    if (!text || text === lastText) return;
    lastText = text;
    if (onText?.(text) === true) stop();
  }

  /** Counted from the end of the one before: a slow phone still has time for the finger. */
  function scanSoon() {
    timer = setTimeout(() => {
      scan();
      if (!stopped) scanSoon();
    }, SCAN_EVERY_MS);
  }

  async function start() {
    if (stopped) return;
    try {
      stream = await getCamera();
    } catch (error) {
      if (!stopped) onError?.(error);
      return;
    }
    if (stopped) {
      stopTracks();
      return;
    }
    if (video) {
      try {
        video.srcObject = stream;
      } catch {}
      const playing = video.play?.();
      if (playing?.catch) playing.catch(() => {});
    }
    scanSoon();
  }

  return { start, stop };
}

async function loadDecoder() {
  try {
    const { decodeQR } = await import("qr/decode.js");
    return decodeQR;
  } catch {
    return null;
  }
}

/** Opens the camera into `into`, previews it and calls onText with each new QR text. */
export function openScanner({ into, onText, onClose }) {
  const doc = into.ownerDocument ?? globalThis.document;
  const opener = doc.activeElement;
  const box = doc.createElement("div");
  box.className = "qr-scan";
  const video = doc.createElement("video");
  for (const name of ["playsinline", "muted", "autoplay"]) video.setAttribute(name, "");
  video.playsInline = true;
  video.muted = true;
  video.autoplay = true;
  const canvas = doc.createElement("canvas");
  const error = doc.createElement("p");
  error.className = "token-gate-error qr-scan-error";
  error.hidden = true;
  const cancel = doc.createElement("button");
  cancel.type = "button";
  cancel.textContent = t("Cancelar");
  box.append(video, canvas, error, cancel);
  into.append(box);

  let closed = false;
  let scanner = null;

  function showError(message) {
    error.textContent = message;
    error.hidden = false;
    scanner?.stop();
  }

  function close() {
    if (closed) return;
    closed = true;
    scanner?.stop();
    doc.removeEventListener?.("visibilitychange", onVisibility);
    if (box.parentNode) box.parentNode.removeChild(box);
    onClose?.();
  }

  function onVisibility() {
    if (doc.visibilityState === "hidden" || doc.hidden) close();
  }

  doc.addEventListener?.("visibilitychange", onVisibility);
  cancel.addEventListener("click", () => {
    close();
    opener?.focus?.();
  });

  function getCamera() {
    const media = globalThis.navigator?.mediaDevices;
    if (!media?.getUserMedia) throw new Error("no camera");
    return media.getUserMedia({ video: { facingMode: "environment" }, audio: false });
  }

  function grab() {
    const width = video.videoWidth;
    const height = video.videoHeight;
    if (!width || !height) return null;
    const scale = Math.min(1, MAX_CAPTURE_SIDE / Math.max(width, height));
    const w = Math.max(1, Math.round(width * scale));
    const h = Math.max(1, Math.round(height * scale));
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) return null;
    context.drawImage(video, 0, 0, w, h);
    return context.getImageData(0, 0, w, h);
  }

  async function begin() {
    const decodeQR = await loadDecoder();
    if (closed) return;
    if (!decodeQR) {
      showError(t("No se pudo cargar el lector de QR. Revisa la conexión y prueba otra vez."));
      return;
    }
    scanner = createScanner({
      video,
      getCamera,
      grab,
      decode: decodeQR,
      onText: (text) => {
        const accepted = onText?.(text) === true;
        if (accepted) close();
        return accepted;
      },
      onError: (failure) => showError(cameraErrorText(failure)),
    });
    await scanner.start();
  }

  begin();
  return { stop: close };
}
