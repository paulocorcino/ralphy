// Unit tests for the `x-text` directive (assets/ui/wb-text.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { textDirective } from "../assets/ui/wb-text.ts";

// An element that counts the text nodes it made and the writes to them.
function element() {
  const el = { made: 0, writes: 0, children: [] };
  Object.defineProperties(el, {
    firstChild: { get: () => el.children[0] ?? null },
    lastChild: { get: () => el.children.at(-1) ?? null },
    textContent: {
      get: () => el.children.map((node) => node.nodeValue).join(""),
      set(text) {
        el.made += 1;
        let held = text;
        const node = { nodeType: 3 };
        Object.defineProperty(node, "nodeValue", {
          get: () => held,
          set(next) {
            el.writes += 1;
            held = next;
          },
        });
        el.children = [node];
      },
    },
  });
  return el;
}

// Binds `x-text` to `el`; the reply shows a value, as a run of the effect does.
function bound(el) {
  let show;
  const evaluateLater = () => (receive) => {
    show = receive;
  };
  textDirective(el, { expression: "text" }, { evaluateLater, effect: (run) => run() });
  return show;
}

test("x-text keeps the text node, and leaves a text that did not change", () => {
  const el = element();
  const show = bound(el);
  show("5 MB");
  show("5 MB");
  assert.deepEqual([el.textContent, el.made, el.writes], ["5 MB", 1, 0]);
  show("6 MB");
  assert.deepEqual([el.textContent, el.made, el.writes], ["6 MB", 1, 1]);
});

test("x-text shows a number, and nothing for a missing value", () => {
  const el = element();
  const show = bound(el);
  show(0);
  assert.equal(el.textContent, "0");
  show();
  assert.equal(el.textContent, "");
  show(null);
  assert.equal(el.textContent, "");
});

test("x-text replaces the markup that was in the element", () => {
  const el = element();
  el.children = [{ nodeType: 3, nodeValue: "a" }, { nodeType: 1, nodeValue: "c" }];
  bound(el)("b");
  assert.equal(el.textContent, "b");
});
