// Unit tests for assets/ui/wb-viewer-render.ts — the rendered body of the
// markdown pane: which file kinds that pane shows, and the anchor of a
// heading that a `#fragment` link names.
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { test } from "node:test";
import assert from "node:assert/strict";
import { slugOf } from "../assets/ui/wb-dbml-draw.ts";
import { isRendered, renderBody } from "../assets/ui/wb-viewer-render.ts";

test("isRendered names the kinds the rendered pane shows", () => {
  // [kind, shown by the rendered pane]
  const rows = [
    ["markdown", true],
    ["mermaid", true],
    ["dbml", true],
    ["html", true],
    ["code", false],
    ["image", false],
    ["diff", false],
    ["note", false],
    ["binary", false],
  ];
  for (const [kind, want] of rows) assert.equal(isRendered(kind), want, kind);
});

test("slugOf makes the anchor of a heading", () => {
  // [heading text, anchor]
  const rows = [
    ["Hello, World!", "hello-world"],
    ["  Fase 2 — Ação  ", "fase-2-ação"],
    ["Already-dashed words", "already-dashed-words"],
  ];
  for (const [text, want] of rows) assert.equal(slugOf(text), want, text);
});

// A `.mmd` file is one diagram: the article holds a single holder whose
// source is the whole file, drawn later when the pane is on screen.
test("a mermaid file is one diagram holder with the whole file as its source", () => {
  const appended = [];
  const article = { innerHTML: "<p>old</p>", append: (el) => appended.push(el) };
  const doc = { createElement: (tag) => ({ tag, className: "", id: "", dataset: {} }) };
  const source = "flowchart TD\n  A[Start] --> B[Finish]\n";
  const pending = renderBody({ kind: "mermaid", content: source, uid: 7 }, article, doc);
  // oxlint-disable-next-line no-restricted-properties -- reads a fake element; the rule is for writes
  assert.equal(article.innerHTML, "");
  assert.equal(appended.length, 1);
  assert.deepEqual(pending, appended);
  assert.deepEqual(pending[0], { tag: "div", className: "mermaid", id: "mmd-7-0", dataset: { src: source } });
});


function element(tag) {
  return { tag, children: [], style: {}, textContent: "", innerHTML: "",
    append(...nodes) { this.children.push(...nodes); },
    prepend(node) { this.children.unshift(node); },
    querySelectorAll: () => [] };
}

// The sanitizer observer checks its input only. Real DOMPurify and DOM output
// are checked separately in the scratch browser verification.
test("Markdown preview separates literal metadata from the parsed body", (t) => {
  const vendor = {};
  runInNewContext(readFileSync(new URL("../assets/ui/vendor/marked.min.js", import.meta.url), "utf8"), vendor);
  const previous = { marked: globalThis.marked, DOMPurify: globalThis.DOMPurify };
  globalThis.marked = vendor.marked;
  let sanitized;
  globalThis.DOMPurify = { sanitize: (html) => { sanitized = html; return html; } };
  t.after(() => Object.assign(globalThis, previous));
  const rows = [
    ["---\ntitle: example\n---\n# Body", [["title", " example"]], "# Body"],
    ["# Body", null, "# Body"],
    ["---\ntitle: example\n# Body", null, "---\ntitle: example\n# Body"],
    ["---\r\ntitle: ação\r\n---\r\n# Body", [["title", " ação"]], "# Body"],
    ['---\ntitle: "one: two"\n---\n# Body', [["title", ' "one: two"']], "# Body"],
    ["---\ndetails: |\n  first\n  second: value\n---\n# Body", [["details", " |\n  first\n  second: value"]], "# Body"],
    ['---\nhtml: <h1>Metadata</h1><img src=x onerror="alert(1)">\n---\n# Body', [["html", ' <h1>Metadata</h1><img src=x onerror="alert(1)">']], "# Body"],
    ["---\n# raw\n: malformed\n  orphan\nkey: value\n\nnext: end\n---", [["# raw"], [": malformed"], ["  orphan"], ["key", " value\n"], ["next", " end"]], ""],
  ];
  const doc = { createElement: element };
  for (const [content, fields, body] of rows) {
    const file = { kind: "markdown", content, uid: 3 };
    const article = element("article");
    assert.deepEqual(renderBody(file, article, doc), [], content);
    assert.equal(sanitized, vendor.marked.parse(body), content);
    assert.equal(file.content, content, "rendering retains the original source");
    if (fields === null) {
      assert.deepEqual(article.children, [], content);
    } else {
      const table = article.children[0];
      assert.equal(table.tag, "table");
      assert.deepEqual(table.children[0].children.map((row) => row.children.map((cell) => cell.textContent)), fields, content);
      assertSourceCells(table.children[0].children);
    }
  }
});

function assertSourceCells(rows) {
  for (const row of rows) {
    for (const cell of row.children) {
      assert.equal(cell.tag, "td");
      assert.equal(cell.style.whiteSpace, "pre-wrap");
      assert.deepEqual(cell.children, []);
    }
    if (row.children.length === 1) assert.equal(row.children[0].colSpan, 2);
  }
}
