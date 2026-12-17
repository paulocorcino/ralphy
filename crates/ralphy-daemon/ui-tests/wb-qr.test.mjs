// Unit tests for assets/ui/wb-qr.ts, over the vendored qrcode-generator.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { wbQr } from "../assets/ui/wb-qr.ts";

const URI =
  "otpauth://totp/ralphy:ralphy-dev?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=ralphy";

test("the QR code is an SVG that CSS sizes, with a margin of 2 modules", (t) => {
  const vendor = {};
  const source = readFileSync(new URL("../assets/ui/vendor/qrcode.js", import.meta.url), "utf8");
  runInNewContext(`${source};this.qrcode = qrcode;`, vendor);
  globalThis.qrcode = vendor.qrcode;
  t.after(() => delete globalThis.qrcode);
  const svg = wbQr(URI);
  assert.match(svg, /^<svg /u);
  assert.doesNotMatch(svg, /width="\d+px"/u, "a fixed size would undo the CSS size");
  // 41 modules for this URI, and 2 modules of white on each side.
  assert.match(svg, /viewBox="0 0 45 45"/u);
});
