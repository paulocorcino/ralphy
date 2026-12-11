// Unit tests for the `x-icon` directive (assets/ui/wb-icon.ts).
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { iconDirective } from "../assets/ui/wb-icon.ts";

after(() => {
  delete globalThis.window;
});

// A lucide whose icons are marked, so a drawing tells whose icon it is.
const LUCIDE = {
  icons: {
    Vault: ["svg", { "stroke-width": 2 }, [["path", { d: "lucide vault" }]]],
    X: ["svg", { "stroke-width": 2 }, [["path", { d: "lucide x" }]]],
  },
  createElement: (node) => node,
};

function svgElement() {
  const attrs = new Map();
  const classes = new Set();
  return {
    attrs,
    classes,
    children: [],
    dataset: {},
    getAttributeNames: () => [...attrs.keys()],
    setAttribute: (key, value) => attrs.set(key, value),
    classList: {
      add: (...names) => names.forEach((name) => classes.add(name)),
      remove: (name) => classes.delete(name),
    },
    replaceChildren(...nodes) {
      this.children = nodes;
    },
  };
}

// The `<svg>` that `x-icon="'<name>'"` draws.
function draw(name) {
  globalThis.window = { lucide: LUCIDE };
  const el = svgElement();
  const utilities = { evaluateLater: () => (done) => done(name), effect: (run) => run() };
  iconDirective(el, { expression: `'${name}'` }, utilities);
  return el;
}

const paths = (el) => el.children.filter(([tag]) => tag === "path").map(([, attrs]) => attrs.d);

test("x-icon 'vault' draws Ralphy's own safe, with lucide's attributes and classes", () => {
  const el = draw("vault");
  assert.ok(paths(el).includes("M17.5 9v6"), "the handle of the safe");
  assert.ok(!paths(el).includes("lucide vault"));
  assert.equal(el.attrs.get("stroke-width"), "1.75");
  assert.equal(el.dataset.lucide, "vault");
  assert.deepEqual([...el.classes], ["lucide", "lucide-vault"]);
  // Control: a name Ralphy does not draw is lucide's.
  assert.deepEqual(paths(draw("x")), ["lucide x"]);
});
