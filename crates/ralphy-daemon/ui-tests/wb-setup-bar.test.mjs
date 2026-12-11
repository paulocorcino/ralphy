// Unit tests for the setup bar (assets/ui/wb-setup-bar.ts) and the Finish setup
// item of the account menu (assets/ui/wb-account.ts): both follow the daemon's
// setup status and keep no copy of their own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bindingNames, fixture, partMarkup, swapFetch } from "./harness.mjs";
import { wbAccount } from "../assets/ui/wb-account.ts";
import { wbSetupBar } from "../assets/ui/wb-setup-bar.ts";

const BAR = "wb-setup-bar.part.html";
const MENU = "wb-account.part.html";
const GLOBALS = ["window", "document"];

const status = (pending, thisPageHasSetup) => ({
  pending,
  next_step: pending ? "name" : null,
  this_page_has_setup: thisPageHasSetup,
});

// A page whose window keeps what it dispatched and the listeners it was given,
// and whose fetch answers the setup status with `current`.
function page(t, current) {
  const saved = GLOBALS.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const events = [];
  const listeners = {};
  globalThis.window = {
    addEventListener: (type, fn) => (listeners[type] ??= []).push(fn),
    dispatchEvent: (e) => events.push(e.type),
  };
  globalThis.document = { visibilityState: "visible", addEventListener() {} };
  const sent = [];
  swapFetch(t, (url, init) => {
    sent.push(`${init.method} ${url}`);
    const body = url === "/api/setup/dismiss" ? fixture("api-setup-dismiss") : current.status;
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
  });
  const hear = (type) => listeners[type]?.forEach((fn) => fn(new CustomEvent(type)));
  return { events, sent, hear, current };
}

const flush = () => new Promise((resolve) => { setImmediate(resolve); });

function bar(t, current) {
  const p = page(t, current);
  return { ...p, data: wbSetupBar() };
}

function menu(t, current) {
  const p = page(t, current);
  return { ...p, data: wbAccount() };
}

test("the setup bar shows while the setup is pending on a page with no setup", async (t) => {
  const { data, sent } = bar(t, { status: status(true, false) });
  assert.equal(data.shown(), false);
  await data.read();
  assert.deepEqual(sent, ["GET /api/setup/status"]);
  assert.equal(data.shown(), true);
  const own = bar(t, { status: status(true, true) });
  await own.data.read();
  assert.equal(own.data.shown(), false);
});

test("the setup bar hides once the setup is done", async (t) => {
  const current = { status: status(true, false) };
  const { data } = bar(t, current);
  await data.read();
  assert.equal(data.shown(), true);
  current.status = status(false, false);
  await data.read();
  assert.equal(data.shown(), false);
});

test("a setup push reads the setup status again", async (t) => {
  const { data, sent, hear } = bar(t, { status: status(true, false) });
  data.init();
  await Promise.resolve();
  assert.deepEqual(sent, ["GET /api/setup/status"]);
  hear("workbench:setup-reread");
  await Promise.resolve();
  assert.deepEqual(sent, ["GET /api/setup/status", "GET /api/setup/status"]);
});

test("a login reads the setup status again, for the bar and for the menu", async (t) => {
  const b = bar(t, { status: status(true, false) });
  b.data.init();
  await Promise.resolve();
  b.sent.length = 0;
  b.hear("workbench:logged-in");
  await Promise.resolve();
  assert.deepEqual(b.sent, ["GET /api/setup/status"]);
  const m = menu(t, { status: status(true, false) });
  m.data.init();
  await Promise.resolve();
  m.sent.length = 0;
  m.hear("workbench:logged-in");
  await Promise.resolve();
  assert.deepEqual(m.sent, ["GET /api/setup/status"]);
});

test("the menu reads the setup status again on workbench:setup-reread", async (t) => {
  const current = { status: status(true, false) };
  const { data, sent, hear } = menu(t, current);
  data.init();
  await flush();
  assert.equal(data.setupPending, true);
  current.status = status(false, false);
  hear("workbench:setup-reread");
  await flush();
  assert.deepEqual(sent, ["GET /api/setup/status", "GET /api/setup/status"]);
  assert.equal(data.setupPending, false);
});

test("dismissing a setup that is already done hides the item", async (t) => {
  const { data, sent, events } = menu(t, { status: status(true, false) });
  await data.readSetup();
  swapFetch(t, (url, init) => {
    sent.push(`${init.method} ${url}`);
    return Promise.resolve({ ok: false, status: 409, json: () => Promise.resolve({}) });
  });
  await data.dismissSetup();
  assert.equal(data.setupPending, false);
  assert.deepEqual(events, ["workbench:setup-reread"]);
});

test("finish setup opens the setup page", async (t) => {
  const { data, events } = menu(t, { status: status(true, false) });
  await data.readSetup();
  assert.equal(data.setupPending, true);
  data.avatarMenu = true;
  data.openFromAvatarMenu("workbench:setup-open");
  assert.deepEqual(events, ["workbench:setup-open"]);
  assert.equal(data.avatarMenu, false);
});

test("dismissing finish setup posts the dismiss", async (t) => {
  const { data, sent, events } = menu(t, { status: status(true, false) });
  await data.readSetup();
  sent.length = 0;
  await data.dismissSetup();
  assert.deepEqual(sent, ["POST /api/setup/dismiss"]);
  assert.equal(data.setupPending, false);
  assert.deepEqual(events, ["workbench:setup-reread"]);
});

// pin: the markup of the bar and the item name members the components have —
// node runs no Alpine over the markup, so only its text shows the bindings.
test("the setup bar and the menu item bind only members of their components", (t) => {
  const pairs = [
    [BAR, bar(t, { status: status(true, false) }).data],
    [MENU, menu(t, { status: status(true, false) }).data],
  ];
  for (const [part, data] of pairs) {
    const markup = partMarkup(part);
    const reads = [...markup.matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)]
      .filter(([, attr]) => attr !== "x-data")
      .flatMap(([, attr, value]) => bindingNames(value).map((n) => [attr, value, n]));
    for (const [attr, value, n] of reads) {
      if (!n.startsWith("$")) assert.ok(n in data, `${part}: ${attr}="${value}" reads ${n}`);
    }
  }
  assert.match(partMarkup(BAR), /x-show="shown\(\)"/u);
  assert.match(partMarkup(MENU), /@click="openFromAvatarMenu\('workbench:setup-open'\)"/u);
  assert.match(partMarkup(MENU), /@click="dismissSetup\(\)"/u);
});

test("the setup bar says the planned words", () => {
  const markup = partMarkup(BAR);
  assert.match(markup, /The setup of this daemon is not finished\./u);
  assert.match(markup, /run <code>ralphy daemon status<\/code> on its computer/u);
  assert.match(markup, />Finish setup<\/button>/u);
});
