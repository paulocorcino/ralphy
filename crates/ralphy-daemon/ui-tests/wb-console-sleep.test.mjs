// The Sleep row of a console's menu: Sleep or Start, and Always on.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeClassList } from "./harness.mjs";
import { ALWAYS_ON_HINT, AWAY_HINT, NO_START_HINT, OLD_PEER_HINT, wireSleep } from "../assets/ui/wb-console-sleep.ts";

const run = () => {};
const READY = { offer: "ready", ask: [] };

function sleepRow({ fields = {}, record = {}, offer = READY, stopped = false, group } = {}) {
  const classList = fakeClassList();
  const win = { _deskId: "a", _deskKind: "agent", _deskRepo: "acme/app", classList, ...fields };
  if (stopped) win.classList.add("placeholder");
  const writes = [];
  wireSleep(win, {
    setWin: (_win, set) => writes.push(set),
    currentDesk: () => [{ id: "a", ...record }],
    askConfirm: () => Promise.resolve(false),
    liveSessions: () => [{ record: "a", deactivation: offer }],
    peerGroups: new Map(group ? [["01ARZ3NDEKTSV4RRFFQ69G5FAV", group]] : []),
  });
  return { item: win._sleepItem(), writes };
}

test("a free console has no sleep row while it runs, and only Start when it stopped", () => {
  assert.equal(sleepRow({ fields: { _deskKind: "console" } }).item, null);
  const fields = { _deskKind: "console", _startRun: () => ({ run, title: "" }) };
  const { item } = sleepRow({ stopped: true, fields });
  assert.deepEqual([item.label, item.run, item.toggle], ["Start", run, undefined]);
});

test("the always on switch shows and writes the desk record, and turns sleep off", () => {
  const off = sleepRow();
  assert.deepEqual([off.item.label, off.item.disabled, off.item.toggle.on], ["Sleep", false, false]);
  off.item.toggle.set(true);
  assert.deepEqual(off.writes, [{ alwaysOn: true }]);
  const { item } = sleepRow({ record: { alwaysOn: true } });
  assert.deepEqual([item.disabled, item.toggle.on], [true, true]);
  assert.equal(item.title, "Turn Always on off first.");
});

test("a watched console does not sleep from here", () => {
  const { item } = sleepRow({ fields: { _term: { watching: true } } });
  assert.deepEqual([item.disabled, item.title], [true, "Another window uses this console."]);
});

test("a console on another machine can be always on when its Ralphy keeps it", () => {
  const fields = { _deskRepo: "01ARZ3NDEKTSV4RRFFQ69G5FAV/acme/app" };
  const { item } = sleepRow({ fields, group: { keepsAlwaysOn: true } });
  assert.deepEqual([item.disabled, item.toggle.disabled], [false, false]);
  assert.equal(item.toggle.title, ALWAYS_ON_HINT);
  const cases = [
    [{ state: "reachable", keepsAlwaysOn: false }, OLD_PEER_HINT],
    [{ state: "asleep", keepsAlwaysOn: false }, AWAY_HINT],
    [{ state: "reachable" }, AWAY_HINT],
    [undefined, AWAY_HINT],
  ];
  for (const [group, title] of cases) {
    const { toggle } = sleepRow({ fields, group }).item;
    assert.deepEqual([toggle.disabled, toggle.title], [true, title]);
  }
  const on = sleepRow({ fields, record: { alwaysOn: true } }).item.toggle;
  assert.equal(on.disabled, false, "a switch that is on can be turned off");
});

test("an agent that does not run offers start, on or off, with its switch", () => {
  const fields = { _startRun: () => ({ run, title: "what it does" }) };
  const { item } = sleepRow({ stopped: true, fields });
  assert.deepEqual([item.label, item.run, item.title], ["Start", run, "what it does"]);
  assert.deepEqual([item.disabled, item.toggle.label], [false, "Always on"]);
  const record = { alwaysOn: true };
  const away = sleepRow({ stopped: true, record, fields: { _startRun: () => null } }).item;
  assert.deepEqual([away.label, away.disabled, away.title], ["Start", true, NO_START_HINT]);
  assert.equal(away.toggle.disabled, false, "Always on can still be turned off");
});
