// QR code of a URL as one SVG path, so the dialog draws it with theme tokens and no raw HTML.
import qrcode from "qrcode-generator";

/** Longest text drawn; a capy-web URL with its token is about 120 characters. */
export const MAX_QR_TEXT = 1024;

/** `{ size, path }` (modules per side, one `h1v1` square per dark module), or null. */
export function qrPath(text) {
  if (!text || text.length > MAX_QR_TEXT) return null;
  const qr = qrcode(0, "M");
  qr.addData(text, "Byte");
  qr.make();
  const size = qr.getModuleCount();
  let path = "";
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      if (qr.isDark(row, col)) path += `M${col} ${row}h1v1h-1z`;
    }
  }
  return { size, path };
}
