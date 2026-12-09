// Unit tests for the mark of a Consoles view row (wb-consoles-view-mark.ts): the
// roster's logo or monogram, and `bi-terminal` when there is none.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { markOf, paintMark } from "../assets/ui/wb-consoles-view-mark.ts";

const SVG = '<svg viewBox="0 0 24 24"><path d="M0 0h24v24H0z"/></svg>';

const roster = [
  { id: "claude", mark: { svg: SVG } },
  { id: "antigravity", mark: { monogram: "A" } },
  { id: "kimi" },
];

// A stand-in element: it records what the paint writes.
function paint(row, purify) {
  const had = Object.getOwnPropertyDescriptor(globalThis, "DOMPurify");
  globalThis.DOMPurify = { sanitize: purify ?? ((h) => h) };
  const el = {
    html: "",
    textContent: "",
    get innerHTML() {
      return this.html;
    },
    set innerHTML(v) {
      this.html = v;
    },
  };
  try {
    paintMark(el, row);
  } finally {
    if (had) Object.defineProperty(globalThis, "DOMPurify", had);
    else delete globalThis.DOMPurify;
  }
  return el;
}

test("a row shows its adapter logo", () => {
  const row = { mark: markOf(roster, "claude", false) };
  assert.equal(row.mark.isPainted, true);
  assert.equal(row.mark.isIcon, false);
  assert.equal(paint(row).html, SVG);
  assert.match(partMarkup("wb-consoles-view.part.html"), /x-effect="paintMark\(\$el, r\)"/u);
});

test("a row shows the monogram", () => {
  const row = { mark: markOf(roster, "antigravity", false) };
  assert.equal(row.mark.cls, "monogram");
  assert.equal(paint(row).textContent, "A");
});

test("a row without a mark shows the terminal icon", () => {
  assert.equal(markOf(roster, "claude", true).isIcon, true);
  assert.equal(markOf(roster, "kimi", false).isIcon, true);
  assert.equal(markOf(roster, "unknown", false).isIcon, true);
  assert.equal(markOf(null, "claude", false).isIcon, true);
  assert.match(partMarkup("wb-consoles-view.part.html"), /bi-terminal" x-show="r\.mark\.isIcon"/u);
});

test("the mark svg is sanitized", () => {
  const evil = { mark: markOf([{ id: "x", mark: { svg: `${SVG}<script>alert(1)</script>` } }], "x", false) };
  const el = paint(evil, (h) => h.replaceAll(/<script>.*<\/script>/gu, ""));
  assert.equal(el.html, SVG);
  assert.doesNotMatch(el.html, /script/u);
});
