// Unit tests for Deactivate: its menu item, its question and its request. The
// shared replies are as the Rust route tests wrote them
// (fixtures/api-sessions-deactivate.json, fixtures/api-sessions-action.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, swapFetch } from "./harness.mjs";
import {
  SLEEP_HINT,
  deactivateItem,
  deactivateWin,
  question,
} from "../assets/ui/wb-console-deactivate.ts";

test("the deactivate reply says the console was deactivated", () => {
  assert.deepEqual(fixture("api-sessions-deactivate"), { deactivated: true });
});

test("the start reply says the console was started", () => {
  assert.deepEqual(fixture("api-sessions-start"), { started: true });
});

test("the action reply names what a click on an inactive console does", () => {
  assert.deepEqual(fixture("api-sessions-action"), { action: "continue" });
});

const READY = { offer: "ready", ask: [] };
const run = () => {};

test("sleep is disabled with its reason when the console cannot sleep", () => {
  const none = deactivateItem(undefined, "", run);
  assert.deepEqual([none.disabled, none.title], [true, "This console cannot sleep."]);
  const held = deactivateItem({ offer: "ready", ask: ["working"] }, "Not now.", run);
  assert.deepEqual([held.label, held.disabled, held.title], ["Sleep", true, "Not now."]);
  const ready = deactivateItem(READY, "", run);
  assert.deepEqual(
    { label: ready.label, disabled: ready.disabled, title: ready.title },
    { label: "Sleep", disabled: false, title: SLEEP_HINT },
  );
  const asking = deactivateItem({ offer: "ready", ask: ["working"] }, "", run);
  assert.equal(asking.label, "Sleep…");
  const starting = deactivateItem({ offer: "blocked", why: "starting" }, "", run);
  assert.deepEqual(
    { disabled: starting.disabled, title: starting.title },
    { disabled: true, title: "The console is still starting." },
  );
});

test("the question names each loss and the text not sent", () => {
  const { message, confirmLabel } = question(["working", "work_processes"]);
  assert.equal(
    message,
    "The agent is working. Its current turn stops. Its work processes end. " +
      "Text you did not send is lost.",
  );
  assert.equal(confirmLabel, "Sleep");
  const ends = question(["conversation_ends"]).message;
  assert.equal(
    ends,
    "This conversation cannot continue: it ends. Text you did not send is lost.",
  );
});

function consoleWin() {
  const written = [];
  const win = {
    _deskRepo: "owner/r",
    _deskDaemonId: null,
    _term: { sessionId: 5, daemonId: null, term: { write: (s) => written.push(s) } },
  };
  return { win, written };
}

function deps(answer) {
  const log = [];
  return {
    log,
    askConfirm: (opts) => {
      log.push(`ask ${opts.title}`);
      return Promise.resolve(answer);
    },
    rest: () => log.push("rest"),
  };
}

test("a deactivation asks its daemon, then puts the window at rest", async (t) => {
  const calls = swapFetch(t, () => Promise.resolve(new Response("{}", { status: 200 })));
  const { win } = consoleWin();
  const d = deps(true);
  await deactivateWin(win, READY, d);
  assert.deepEqual(
    calls.map((c) => [c.url, c.init.method]),
    [["/api/sessions/deactivate?id=5&repo=owner%2Fr", "POST"]],
  );
  assert.deepEqual(d.log, ["rest"]);
  assert.equal(win._ending, true, "the end that follows is this page's");
});

test("a deactivation that may lose something asks first, and a no does nothing", async (t) => {
  const calls = swapFetch(t, () => Promise.resolve(new Response("{}", { status: 200 })));
  const d = deps(false);
  await deactivateWin(consoleWin().win, { offer: "ready", ask: ["waiting"] }, d);
  await deactivateWin(consoleWin().win, { offer: "blocked", why: "starting" }, d);
  assert.deepEqual(d.log, ["ask Put this console to sleep?"]);
  assert.equal(calls.length, 0);
});

test("a refused deactivation says why in the console and keeps it running", async (t) => {
  swapFetch(t, () => Promise.resolve(new Response("busy", { status: 409 })));
  const { win, written } = consoleWin();
  const d = deps(true);
  await deactivateWin(win, READY, d);
  assert.deepEqual(written, ["\r\n[deactivate failed — busy]\r\n"]);
  assert.deepEqual(d.log, []);
  assert.equal(win._ending, false, "a later end of its own still rests the window");
});
