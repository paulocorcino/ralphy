// Unit tests for the neighbor bar (assets/ui/wb-neighbor-bar.ts): it shows
// while the daemon reports a neighbor and the login is off.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bindingNames, partMarkup, swapFetch } from "./harness.mjs";
import { wbNeighborBar } from "../assets/ui/wb-neighbor-bar.ts";

const PART = "wb-neighbor-bar.part.html";
const GLOBALS = ["window", "document"];

// The bar as Alpine builds it, with a window that keeps what it dispatched
// and a fetch that answers the security state with `state`.
function page(t, state) {
  const saved = GLOBALS.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const events = [];
  globalThis.window = { addEventListener() {}, dispatchEvent: (e) => events.push(e.type) };
  globalThis.document = { visibilityState: "visible", addEventListener() {} };
  const sent = [];
  swapFetch(t, (url, init) => {
    sent.push([init.method, url]);
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(state) });
  });
  const data = wbNeighborBar();
  data.$store = { connection: { security: { requireLogin: state.require_login } } };
  return { data, events, sent };
}

const state = (neighbor_warning, require_login) => ({
  token_set: true,
  password_set: false,
  totp_enrolled: false,
  require_login,
  remote_images: false,
  web_content: false,
  neighbor_warning,
});

test("the neighbor bar shows for an open daemon with a neighbor", async (t) => {
  const { data, sent } = page(t, state(true, false));
  assert.equal(data.shown(), false);
  await data.read();
  assert.deepEqual(sent, [["GET", "/api/security/state"]]);
  assert.equal(data.shown(), true);
  const none = page(t, state(false, false));
  await none.data.read();
  assert.equal(none.data.shown(), false);
});

test("the neighbor bar hides once the login is on", async (t) => {
  const { data } = page(t, state(true, true));
  await data.read();
  assert.equal(data.shown(), false);
  // The login turned on after the read: the page's security fact says so.
  const late = page(t, state(true, false));
  await late.data.read();
  late.data.$store.connection.security.requireLogin = true;
  assert.equal(late.data.shown(), false);
});

// pin: the button of the bar calls openSetup —
// node runs no Alpine over the markup, so only its text shows the button.
test("the neighbor bar button opens the login setup", (t) => {
  const { data, events } = page(t, state(true, false));
  data.openSetup();
  assert.deepEqual(events, ["workbench:security-open"]);
  const markup = partMarkup(PART);
  assert.match(markup, /@click="openSetup\(\)"[^>]*>[^<]*</u);
  assert.match(markup, /x-show="shown\(\)"/u);
  for (const [, attr, value] of markup.matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)) {
    if (attr === "x-data") continue;
    for (const n of bindingNames(value)) {
      if (!n.startsWith("$")) assert.ok(n in data, `${attr}="${value}" reads ${n}`);
    }
  }
});

test("the neighbor bar says the planned words", () => {
  const markup = partMarkup(PART);
  assert.match(
    markup,
    /<span>Another account on this computer also uses Ralphy\. Turn on the login so that it cannot open your consoles\.<\/span>/u,
  );
  assert.match(markup, />Turn on the login<\/button>/u);
});
