// Unit tests for assets/ui/wb-notes-editor.ts: the load of the note editor on
// the first card, with fake script loads.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createNoteEditor } from "../assets/ui/wb-notes-editor.ts";

const settle = () =>
  new Promise((resolve) => {
    setTimeout(resolve, 0);
  });

// A `<script>` element whose `fire` plays the browser's `load` on it.
function element() {
  const listeners = new Map();
  return {
    src: "",
    addEventListener: (type, fn) => listeners.set(type, fn),
    fire: (type) => listeners.get(type)(),
  };
}

// A page whose `<head>` keeps the `<script>` elements appended to it.
function scriptPage() {
  const scripts = [];
  const document = { createElement: element, head: { append: (el) => scripts.push(el) } };
  const window = {
    document,
    define: () => {},
    fetch: () => Promise.resolve({ ok: true, status: 200, blob: () => Promise.resolve({}) }),
  };
  return { scripts, window, document };
}

test("the first note card loads mermaid before the editor", async () => {
  const { scripts, window, document } = scriptPage();
  const editor = createNoteEditor({ window, document, consoleHost: null });
  const card = { querySelector: (sel) => (sel === ".note-body" ? {} : null) };
  const mounted = editor.mountEditor(card, "");
  await settle();
  assert.deepEqual(
    scripts.map((s) => s.src),
    ["vendor/mermaid.min.js"],
    "the editor waits for mermaid",
  );
  window.mermaid = {};
  scripts[0].fire("load");
  await settle();
  assert.deepEqual(
    scripts.map((s) => s.src),
    ["vendor/mermaid.min.js", "vendor/crepe/crepe.js"],
  );
  scripts[1].fire("load");
  assert.equal(await mounted, null, "no editor mounts without CrepeLean");
});
