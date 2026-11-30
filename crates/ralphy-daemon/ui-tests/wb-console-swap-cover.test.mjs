// A swap of the maximized console, driven through the real cover rule, window
// states and column paint, with fake windows and no page.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createDormancy } from "../assets/ui/wb-console-dormancy.ts";
import { createStageColumns } from "../assets/ui/wb-stage-columns.ts";
import { createStageWindow } from "../assets/ui/wb-stage-window.ts";
import { fakeClassList } from "./harness.mjs";

const noop = () => {};

// A console inside the viewport. It has no terminal until it wakes.
function console_(id, { maximized = false, asleep = false } = {}) {
  const classList = fakeClassList(...(maximized ? ["maximized"] : []));
  return {
    _deskId: id,
    _visible: true,
    _covered: !maximized,
    _dormant: asleep,
    _dormantSession: asleep ? id : null,
    _dormantTimer: null,
    _termWiring: {},
    _term: asleep ? null : { sessionId: id, fit: { fit: noop }, uncovered: noop },
    classList,
    style: { setProperty: noop, removeProperty: noop },
    querySelector: (selector) => (selector === ".session-body" ? {} : null),
  };
}

// The stage of `wins`, and the sessions a terminal was attached for.
function stageOf(wins) {
  const attached = [];
  const find = (id) => wins.find((w) => w._deskId === id) ?? null;
  const workspace = { scrollLeft: 0, scrollTop: 0, clientWidth: 1200, clientHeight: 800, classList: fakeClassList() };
  const stage = {
    style: {},
    querySelector: () => wins.find((w) => w.classList.contains("maximized")) ?? null,
    querySelectorAll: () => [],
  };
  let stageWindow = null;
  const dormancy = createDormancy({
    window: {},
    document: { dispatchEvent: noop },
    wins: new Set(wins),
    stack: { setFocusHook: noop },
    sync: { hasPending: () => false },
    applyKeyBar: noop,
    budget: () => ({ scheduleGpu: noop }),
    fillsViewport: (win) => stageWindow.fillsViewport(win),
    isFull: () => false,
    windowShown: () => true,
    attachTerminal: (_body, opts) => {
      attached.push(opts.id);
      return { sessionId: opts.id, fit: { fit: noop }, uncovered: noop };
    },
    scheduleDeskFlush: noop,
    revivePlaceholders: async () => {},
  });
  stageWindow = createStageWindow({
    document: { dispatchEvent: noop },
    workspace: () => workspace,
    stage: () => stage,
    focusWin: noop,
    setWin: noop,
    heldByFence: () => false,
    refreshCover: dormancy.refreshCover,
  });
  const columns = createStageColumns({
    OPTS: { autoBoot: true },
    wins: new Set(wins),
    workspace: () => workspace,
    stage: () => stage,
    popups: { entries: () => [] },
    desk: () => [],
    focusWin: noop,
    setMax: stageWindow.setMax,
    paintMaxButton: noop,
    syncMaxLock: stageWindow.syncMaxLock,
    syncMaxPin: noop,
    applyExtent: noop,
    holdCover: dormancy.holdCover,
    list: () => [],
    paintFenceColumns: noop,
    fenceList: () => [],
    readFenceRects: () => [],
    readWindowRects: () => [],
    findWindow: find,
    tearDownMember: noop,
  });
  return { columns, attached };
}

test("a swap of the maximize wakes the chosen console and no console that stays covered", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const a = console_("a", { maximized: true });
  const b = console_("b", { asleep: true });
  const c = console_("c", { asleep: true });
  const { columns, attached } = stageOf([a, b, c]);
  columns.applyColumns([{ id: "b", index: 0, count: 1 }], { unmax: "a" });
  assert.deepEqual(attached, ["b"]);
  assert.equal(c._dormant, true);
});
