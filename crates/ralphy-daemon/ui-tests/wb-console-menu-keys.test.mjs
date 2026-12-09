// Unit tests for the keys of assets/ui/wb-console-menu.ts: Alt+Shift+R and
// Alt+Shift+<digit> from every view of the sidebar. The key goes through the
// command list (`dispatchKey`), as the page's listener sends it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent } from "./harness.mjs";
import { dispatchKey } from "../assets/ui/wb-commands.ts";

const ROSTER = [{ id: "claude", label: "claude", accelerator: "1" }];

const chord = (code) => ({
  type: "keydown",
  key: "",
  altKey: true,
  shiftKey: true,
  ctrlKey: false,
  metaKey: false,
  code,
  preventDefault() {},
});

// A menu on a project, with its keys bound, and the launches and unfolds it makes.
function menu() {
  const focused = [];
  const unfolds = [];
  const { scope, shell } = loadComponent("wbConsoleMenu", {
    document: {
      dispatchEvent: (e) => (e.type === "workbench:consoles-unfold" ? unfolds.push("unfold") : 0),
    },
    magics: {
      $nextTick: (callback) => callback?.(),
      $refs: { consoleRun: { focus: () => focused.push("run") } },
    },
  });
  shell.$store.projects.roster = ROSTER;
  shell.$store.projects.setOpen("o/r");
  scope.init();
  const launches = [];
  const real = globalThis.WBConsole;
  globalThis.WBConsole = { open: (o) => launches.push(o), count: () => 0 };
  const restore = () => {
    globalThis.WBConsole = real;
  };
  return { scope, shell, focused, unfolds, launches, restore };
}

const press = (code) => dispatchKey(chord(code), "page", () => false);

test("the run shortcut opens the Projects view", () => {
  const { scope, shell, focused, unfolds, restore } = menu();
  try {
    shell.sideOpen = false;
    assert.equal(press("KeyR"), true);
    assert.equal(shell.sideOpen, true);
    assert.equal(shell.sideView, "projects");
    assert.deepEqual(unfolds, ["unfold"]);
    assert.equal(scope.agentMenu, true);
    assert.equal(scope.consoleRunOpen, true);
    assert.deepEqual(focused, ["run"]);
  } finally {
    restore();
  }
});

test("a digit from another view opens the menu", () => {
  const { scope, shell, unfolds, launches, restore } = menu();
  try {
    shell.sideOpen = true;
    shell.sideView = "changes";
    assert.equal(press("Digit1"), true);
    assert.equal(shell.sideOpen, true);
    assert.equal(shell.sideView, "projects");
    assert.deepEqual(unfolds, ["unfold"]);
    assert.equal(scope.agentMenu, true);
    assert.deepEqual(launches, []);
  } finally {
    restore();
  }
});

test("the run shortcut never closes the menu", () => {
  const { scope, shell, restore } = menu();
  try {
    shell.sideOpen = true;
    shell.sideView = "projects";
    press("KeyR");
    assert.equal(scope.agentMenu, true);
    press("KeyR");
    assert.equal(scope.agentMenu, true);
    assert.equal(shell.sideOpen, true);
  } finally {
    restore();
  }
});

test("a digit from the Projects view launches", () => {
  const { scope, shell, unfolds, launches, restore } = menu();
  try {
    shell.sideOpen = true;
    shell.sideView = "projects";
    shell.$store.tabs.active = "consoles";
    assert.equal(press("Digit1"), true);
    assert.deepEqual(launches, [{ repo: "o/r", agent: "claude", checkout: null }]);
    assert.deepEqual(unfolds, []);
    assert.equal(scope.agentMenu, false);
  } finally {
    restore();
  }
});
