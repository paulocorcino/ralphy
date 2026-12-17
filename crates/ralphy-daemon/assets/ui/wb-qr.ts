// Render a URI to a QR code (vendored qrcode-generator, offline). The SVG has no
// fixed size: CSS sizes it, and its modules stay sharp at any size and screen scale.
export function wbQr(uri: string): string {
  try {
    const qr = qrcode(0, "M"); // type 0 = auto-size, error-correction M
    qr.addData(uri);
    qr.make();
    // One unit per module and 2 of white: the padding of `.totp-qr` adds the rest of the margin.
    return qr.createSvgTag({ cellSize: 1, margin: 2, scalable: true });
  } catch (e) {
    return '<div class="qr-fail">could not render QR</div>';
  }
}
