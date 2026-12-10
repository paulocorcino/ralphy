// Unit tests for assets/ui/wb-console-menu.ts, the Alpine component
// `wbConsoleMenu` behind the `+` of the Consoles view: the New-console menu,
// its Run field and its keys. Each is built with `loadComponent`, so every
// test here also fails when the component reads a shell() name it does not
// list in `uses`, or assigns a shell() field (ADR-0073 D4).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { loadComponent, partMarkup, runIn, UI, valueIn } from "./harness.mjs";

const VIEW_PART = "wb-consoles-view.part.html";

const ROSTER = [
  { id: "claude", label: "claude", accelerator: "1" },
  { id: "codex", label: "codex", accelerator: "2" },
];

// The markup of the element that carries `x-data="wbConsoleMenu"`, from its
// opening tag to the end of the part.
function menuMarkup() {
  const html = partMarkup(VIEW_PART);
  const at = html.indexOf('x-data="wbConsoleMenu"');
  assert.ok(at > 0, "the Consoles view holds the Consoles menu");
  return html.slice(html.lastIndexOf("<", at));
}

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function attrOf(markup, cls, attr) {
  const tag = markup.match(new RegExp(`<[^>]*class="[^"]*\\b${cls}\\b[^"]*"[^>]*>`, "u"));
  assert.ok(tag, `the menu has an element of class ${cls}`);
  const value = tag[0].match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

test("the plus opens the Consoles menu", () => {
  const { scope, shell } = loadComponent("wbConsoleMenu", { magics: { $nextTick: () => {} } });
  shell.$store.projects.roster = ROSTER;
  shell.$store.projects.setOpen("o/r");
  const markup = menuMarkup();

  runIn(scope, attrOf(markup, "consoles-plus", "@click"));
  assert.equal(valueIn(scope, attrOf(markup, "console-menu", "x-show")), true);

  const rows = scope.consoleItems();
  assert.deepEqual(
    rows.map((r) => [r.label, r.digit]),
    [
      ["claude", "1"],
      ["codex", "2"],
      ["console", "0"],
    ],
  );
  const runShown = attrOf(markup, "row-run", "x-show");
  const withRun = rows.filter((it) => valueIn({ it }, runShown));
  assert.deepEqual(
    withRun.map((r) => r.digit),
    ["0"],
  );
  assert.match(markup, /class="row-run"[^>]*>Run…/u);
});

// The `+` sits at the right of the head. On a phone 390px wide, with the `+`
// 8px from the right edge, the menu must stay inside the viewport.
test("the Consoles menu stays inside the viewport", () => {
  const css = readFileSync(join(UI, "styles", "02-rail-sidebar.css"), "utf8");
  const rule = css.match(/\n\.consoles-add \.dropdown \{([^}]*)\}/u);
  assert.ok(rule, "the menu of the + has its own rule");
  const right = rule[1].match(/\bright:\s*(-?\d+)(?:px)?;/u);
  const maxWidth = rule[1].match(/max-width:\s*calc\(100vw - (\d+)px\);/u);
  assert.ok(right && maxWidth, "the rule sets right and max-width");

  const viewport = 390;
  const plusRight = viewport - 8;
  const menuRight = plusRight - Number(right[1]);
  const width = Math.min(1000, viewport - Number(maxWidth[1]));
  assert.ok(menuRight <= viewport, `the right edge ${menuRight} is inside ${viewport}`);
  assert.ok(menuRight - width >= 0, `the left edge ${menuRight - width} is inside the viewport`);
});

// ADR-0063 §3: a NEW console opens in the checkout selected at the moment of
// the click, and in the primary when none is — the console keeps it afterwards
// (the title comes from the daemon's announcement, never from this selection).
// A console is born in the primary whatever the Files chip shows (ADR-0063,
// amendment 2026-09-16 b): the selection is what the panels LOOK at; only the
// console's own title switcher moves it.
test("newConsole opens the agent in the primary even under a selected checkout", () => {
  const { scope: state, shell } = loadComponent("wbConsoleMenu");
  const calls = [];
  const real = globalThis.WBConsole;
  // The component reaches `WBConsole` as a bare global; the real one needs a DOM.
  globalThis.WBConsole = { open: (o) => calls.push(o), count: () => 0 };
  try {
    shell.$store.tabs.active = "consoles";
    state.$store.projects.setOpen("o/r");
    shell.$store.checkouts.checkouts = { "o/r": "wt-a" };
    state.newConsole("claude");
    shell.$store.checkouts.checkouts = {};
    state.newConsole("codex");
  } finally {
    globalThis.WBConsole = real;
  }
  assert.deepEqual(calls, [
    { repo: "o/r", agent: "claude", checkout: null },
    { repo: "o/r", agent: "codex", checkout: null },
  ]);
});

test("Alt+Shift+R from another tab opens the Consoles tab and its menu", () => {
  const { scope: state, shell } = loadComponent("wbConsoleMenu");
  const calls = [];
  state.$nextTick = () => {};
  shell.$store.tabs.activate = (tab) => {
    calls.push("activate:" + tab);
    shell.$store.tabs.active = tab;
  };
  shell.$store.tabs.active = "code";

  state.openConsoleRunMenu();
  assert.deepEqual(calls, ["activate:consoles"]);
  assert.equal(state.agentMenu, true);
  assert.equal(state.consoleRunOpen, true);
});

test("the consoles menu names the open project, or Home when none is open", () => {
  const { scope: state } = loadComponent("wbConsoleMenu");
  assert.equal(state.consoleMenuHead(), "Home (no project open)");
  assert.equal(state.consoleMenuTitle(), "");
  state.$store.projects.setOpen("o/r");
  assert.equal(state.consoleMenuHead(), "r");
  assert.equal(state.consoleMenuTitle(), state.$store.projects.projectTitle("o/r"));
});

test("a menu row shows its adapter's logo, and the console row the terminal icon", () => {
  const { scope, shell } = loadComponent("wbConsoleMenu", { magics: { $nextTick: () => {} } });
  shell.$store.projects.roster = [
    { id: "claude", label: "claude", accelerator: "1", mark: { svg: "<svg></svg>" } },
    { id: "codex", label: "codex", accelerator: "2", mark: { monogram: "C" } },
  ];
  shell.$store.projects.setOpen("o/r");
  const markup = menuMarkup();
  const painted = attrOf(markup, "console-row-mark", "x-show");
  const icon = attrOf(markup, "bi-terminal", "x-show");

  const rows = scope.consoleItems();
  assert.deepEqual(
    rows.map((it) => [it.label, valueIn({ it }, painted), valueIn({ it }, icon), it.mark.cls]),
    [
      ["claude", true, false, "logo"],
      ["codex", true, false, "monogram"],
      ["console", false, true, ""],
    ],
  );
});

test("a row that offers Try anyway shows no digit", () => {
  const { scope, shell } = loadComponent("wbConsoleMenu", { magics: { $nextTick: () => {} } });
  shell.$store.projects.roster = [
    { id: "claude", label: "claude", accelerator: "1" },
    { id: "kimi", label: "kimi", accelerator: "4", available: false },
  ];
  shell.$store.projects.setOpen("o/r");
  const shown = menuMarkup().match(/x-show="([^"]*)" x-text="it\.digit"/u)[1];
  assert.deepEqual(
    scope.consoleItems().map((it) => [it.label, valueIn({ it }, shown)]),
    [
      ["claude", true],
      ["kimi", false],
      ["console", true],
    ],
  );
});
