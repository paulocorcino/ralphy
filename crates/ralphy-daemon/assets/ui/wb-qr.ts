// Render an otpauth:// URI to an <img> QR (vendored qrcode-generator, offline).
export function wbQr(uri: string): string {
  try {
    const qr = qrcode(0, "M"); // type 0 = auto-size, error-correction M
    qr.addData(uri);
    qr.make();
    return qr.createImgTag(4, 8); // cellSize 4px, margin 8 modules
  } catch (e) {
    return '<div class="qr-fail">could not render QR</div>';
  }
}
