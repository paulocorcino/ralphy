// The Sleep row of an agent console's menu: Sleep or Wake, and Always on.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeClassList } from "./harness.mjs";
import { PEER_HINT, wireSleep } from "../assets/ui/wb-console-sleep.ts";

const run = () => {};
const READY = { offer: "ready", ask: [] };

function sleepRow({ fields = {}, record = {}, offer = READY, plan, stopped = false } = {}) {
  const classList = fakeClassList();
  const win = { _deskId: "a", _deskKind: "agent", _deskRepo: "acme/app", classList, ...fields };
  if (stopped) win.classList.add("placeholder");
  const writes = [];
  wireSleep(win, {
    setWin: (_win, set) => writes.push(set),
    currentDesk: () => [{ id: "a", ...record }],
    askConfirm: () => Promise.resolve(false),
    liveSessions: () => [{ record: "a", deactivation: offer, automatic_sleep: plan }],
  });
  return { item: win._sleepItem(), writes };
}

test("a free console has no sleep row", () => {
  assert.equal(sleepRow({ fields: { _deskKind: "console" } }).item, null);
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

test("a console on another machine can sleep, and its switch is off limits", () => {
  const { item } = sleepRow({ fields: { _deskRepo: "01ARZ3NDEKTSV4RRFFQ69G5FAV/acme/app" } });
  assert.equal(item.disabled, false);
  assert.deepEqual([item.toggle.disabled, item.toggle.title], [true, PEER_HINT]);
});

test("a console that does not run offers wake, or a disabled sleep, with its switch", () => {
  const asleep = sleepRow({ stopped: true, fields: { _wakeRun: () => run } }).item;
  assert.deepEqual([asleep.label, asleep.run], ["Wake", run]);
  const record = { alwaysOn: true };
  const ended = sleepRow({ stopped: true, record, fields: { _wakeRun: () => null } }).item;
  assert.deepEqual([ended.label, ended.disabled], ["Sleep", true]);
  assert.equal(ended.title, "This console does not run.");
  assert.equal(ended.toggle.disabled, false, "Always on can still be turned off");
});

test("the sleep row says what the automatic sleep does with the console", () => {
  assert.equal(sleepRow().item.note, "", "the automatic sleep is off");
  const { item } = sleepRow({ plan: { held: "scheduled_tasks" } });
  assert.equal(item.note, "Stays awake: it has a scheduled task");
});
