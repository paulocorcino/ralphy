// Unit tests for the neighbor list of the login page
// (assets/ui/wb-login-neighbors.ts), with the shared reply of
// `GET /api/neighbors` (fixtures/api-neighbors.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { bindingNames, fixture, partMarkup, swapFetch } from "./harness.mjs";
import { wbLoginNeighbors } from "../assets/ui/wb-login-neighbors.ts";

const GLOBALS = ["window", "document"];

// The component on a page at `href`, with a window that keeps its listeners
// and a fetch that answers every call with `reply` and keeps the routes asked.
// The test files share one process, so `t.after` puts the globals back.
function page(t, { href = "http://127.0.0.1:7257/", reply = fixture("api-neighbors") } = {}) {
  const saved = GLOBALS.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const url = new URL(href);
  const listeners = {};
  globalThis.window = {
    location: { protocol: url.protocol, hostname: url.hostname, host: url.host },
    addEventListener(name, fn) {
      (listeners[name] ??= []).push(fn);
    },
    dispatchEvent() {},
  };
  globalThis.document = { addEventListener() {} };
  const sent = [];
  swapFetch(t, (route) => {
    sent.push(route);
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(reply) });
  });
  const data = wbLoginNeighbors();
  data.init();
  const fire = async (name, detail) => {
    for (const fn of listeners[name] ?? []) fn({ detail });
    await new Promise((resolve) => {
      setImmediate(resolve);
    });
  };
  return { data, sent, fire };
}

test("a neighbor link keeps the host and changes only the port", (t) => {
  const { data } = page(t, { href: "http://10.1.1.50:7257/" });
  assert.equal(data.hrefFor({ name: "b", avatar: "x", port: 7258 }), "http://10.1.1.50:7258/");
});

test("a neighbor link through localhost keeps localhost", (t) => {
  const { data } = page(t, { href: "http://localhost:7257/" });
  assert.equal(data.hrefFor({ name: "b", avatar: "x", port: 7258 }), "http://localhost:7258/");
});

test("no neighbor shows no list", async (t) => {
  const { data, sent, fire } = page(t, { reply: { neighbors: [] } });
  await fire("workbench:auth-read", { authed: false, password: false, policy: "session" });
  assert.deepEqual(sent, ["/api/neighbors"]);
  assert.equal(data.hasNeighbors(), false);
});

test("the list is read once before login and shows each neighbor", async (t) => {
  const { data, sent, fire } = page(t);
  await fire("workbench:auth-read", { authed: false, password: false, policy: "session" });
  await fire("workbench:auth-read", { authed: false, password: false, policy: "session" });
  assert.deepEqual(sent, ["/api/neighbors"]);
  assert.equal(data.hasNeighbors(), true);
  assert.equal(data.neighbors[0].name, "bravo");
  const markup = partMarkup("wb-login.part.html");
  assert.match(markup, /x-data="wbLoginNeighbors"/u);
  const start = markup.indexOf('x-data="wbLoginNeighbors"');
  const block = markup.slice(start, markup.indexOf("</nav>", start));
  for (const [, attr, value] of block.matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)) {
    if (attr === "x-data" || attr === "x-for") continue;
    for (const n of bindingNames(value)) {
      if (n.startsWith("$") || n === "n") continue;
      assert.ok(n in data, `${attr}="${value}" reads ${n}`);
    }
  }
});

test("the list is not read after login", async (t) => {
  const { data, sent, fire } = page(t);
  await fire("workbench:auth-read", { authed: true, password: false, policy: "session" });
  assert.deepEqual(sent, []);
  assert.equal(data.hasNeighbors(), false);
});
