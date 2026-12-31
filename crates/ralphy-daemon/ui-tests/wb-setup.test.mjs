// Unit tests for the setup page (assets/ui/wb-setup.ts) and its setup code
// (assets/ui/wb-setup-code.ts): the code comes from the address once, is
// traded once, and is traded again when a setup route answers 401.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { bindingNames, fixture, partMarkup, swapFetch } from "./harness.mjs";
import { forgetSetupCode, readSetupFragment } from "../assets/ui/wb-setup-code.ts";
import { wbSetup } from "../assets/ui/wb-setup.ts";
import { SETUP_AVATARS } from "../assets/ui/wb-setup-steps.ts";

const PART = "wb-setup.part.html";
const GLOBALS = ["window", "document"];
const CODE = "0123456789abcdef0123456789abcdef";

function reply(status, body) {
  const text = typeof body === "string" ? body : JSON.stringify(body ?? "");
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status,
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(text),
  });
}

// The page as Alpine builds it, at the address `hash`. `answers` maps
// "<METHOD> <url>" to a list of `[status, body]`, used in order; a route
// with no answer left gets 200 and its fixture.
function page(t, { hash = "", answers = {} } = {}) {
  const saved = GLOBALS.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  forgetSetupCode();
  const replaced = [];
  globalThis.window = {
    location: { hash, pathname: "/", search: "" },
    history: { state: null, replaceState: (_s, _t, url) => replaced.push(url) },
    addEventListener() {},
    dispatchEvent() {},
  };
  globalThis.document = { visibilityState: "visible", addEventListener() {} };
  const defaults = {
    "POST /api/setup/code": fixture("api-setup-code"),
    "GET /api/setup": fixture("api-setup"),
    "GET /api/identity": { name: "forge", avatar: SETUP_AVATARS[2] },
    "POST /api/setup/identity": fixture("api-setup-identity"),
    "POST /api/setup/step": fixture("api-setup-step"),
  };
  const sent = [];
  swapFetch(t, (url, init) => {
    const key = `${init.method} ${url}`;
    sent.push({ key, body: init.body });
    const queued = answers[key]?.shift();
    return queued ? reply(...queued) : reply(200, defaults[key]);
  });
  const data = wbSetup();
  const identityReads = [];
  data.$store = {
    connection: {
      identityMark: () => "🤖",
      loadIdentity: () => {
        identityReads.push(true);
        return Promise.resolve();
      },
    },
  };
  return { data, sent, replaced, identityReads };
}

const posts = (sent, key) => sent.filter((s) => s.key === key);

test("the setup fragment is read and removed from the address", () => {
  const replaced = [];
  const location = { hash: `#setup=${CODE}`, pathname: "/", search: "" };
  const history = { state: null, replaceState: (_s, _t, url) => replaced.push(url) };
  assert.equal(readSetupFragment(location, history), CODE);
  assert.deepEqual(replaced, ["/"]);
});

test("a page with no setup fragment trades nothing", async (t) => {
  const history = { state: null, replaceState: () => assert.fail("the address changed") };
  assert.equal(readSetupFragment({ hash: "", pathname: "/", search: "" }, history), null);
  const { data, sent, replaced } = page(t, { hash: "" });
  await data.init();
  assert.deepEqual(
    sent.map((s) => s.key),
    ["GET /api/setup/status"],
    "a daemon with no pending setup is only asked about it",
  );
  assert.deepEqual(replaced, []);
  assert.equal(data.pageShown(), false);
});

const PENDING = { pending: true, next_step: "name", this_page_has_setup: false };

test("a page with no code opens a pending setup when the daemon allows it", async (t) => {
  const { data, sent } = page(t, {
    answers: {
      "GET /api/setup/status": [[200, PENDING]],
      "GET /api/setup": [[401, ""]],
    },
  });
  await data.init();
  assert.equal(data.stepShown(), true);
  assert.equal(data.codeShown(), false);
  assert.deepEqual(posts(sent, "POST /api/setup/open").length, 1);
  assert.deepEqual(posts(sent, "POST /api/setup/code"), []);
});

test("on the setup gate a page with no code asks for the code", async (t) => {
  const { data } = page(t, {
    answers: {
      "GET /api/setup/status": [[200, PENDING]],
      "GET /api/setup": [[401, ""]],
      "POST /api/setup/open": [[401, ""]],
    },
  });
  await data.init();
  assert.equal(data.codeShown(), true);
  assert.equal(data.stepShown(), false);
});

test("the setup code is posted once", async (t) => {
  const { data, sent } = page(t, { hash: `#setup=${CODE}` });
  await data.init();
  const trades = posts(sent, "POST /api/setup/code");
  assert.deepEqual(
    trades.map((s) => s.body),
    [`code=${CODE}`],
  );
  assert.equal(data.stepShown(), true);
  assert.equal(data.name, "forge");
  assert.equal(data.avatar, 2);
});

test("step 1 shows only once the daemon's name is known", async (t) => {
  const { data } = page(t, { hash: `#setup=${CODE}` });
  const send = globalThis.fetch;
  const shownAtRead = [];
  globalThis.fetch = (url, init) => {
    if (url === "/api/identity") shownAtRead.push(data.stepShown());
    return send(url, init);
  };
  await data.init();
  assert.deepEqual(shownAtRead, [false], "a name typed before the reply would be lost");
  assert.equal(data.stepShown(), true);
});

test("a trade of the code and a close ask the setup status to be read again", async (t) => {
  const { data } = page(t, { hash: `#setup=${CODE}` });
  const events = [];
  window.dispatchEvent = (e) => events.push(e.type);
  await data.init();
  assert.ok(events.includes("workbench:setup-reread"), events.join(", "));
  events.length = 0;
  data.close();
  assert.deepEqual(events, ["workbench:setup-reread"]);
});

test("a setup page closes when another page ended the setup", async (t) => {
  const { data } = page(t, {
    hash: `#setup=${CODE}`,
    answers: { "GET /api/setup/status": [[200, PENDING], [200, { ...PENDING, pending: false }]] },
  });
  await data.init();
  await data.closeWhenDone();
  assert.equal(data.pageShown(), true, "the setup is still pending");
  data.busy = true;
  await data.closeWhenDone();
  assert.equal(data.pageShown(), true, "this page is ending the setup");
  data.busy = false;
  await data.closeWhenDone();
  assert.equal(data.pageShown(), false);
});

test("a second read of the identity keeps the name typed in step 1", async (t) => {
  const { data } = page(t, { hash: `#setup=${CODE}` });
  await data.init();
  data.name = "kiln";
  await data.readIdentity();
  assert.equal(data.name, "kiln");
});

test("a 401 from a setup route trades the code again", async (t) => {
  const { data, sent } = page(t, {
    hash: `#setup=${CODE}`,
    answers: { "POST /api/setup/step": [[401, ""]] },
  });
  await data.init();
  const opened = sent.length;
  await data.skipStep();
  assert.deepEqual(
    sent.slice(opened).map((s) => [s.key, s.body]),
    [
      ["POST /api/setup/step", "step=name&outcome=skipped"],
      ["POST /api/setup/code", `code=${CODE}`],
      ["POST /api/setup/step", "step=name&outcome=skipped"],
    ],
  );
  assert.equal(data.step, 2);
});

test("a name the daemon refuses shows its reason", async (t) => {
  const reason = "'run' is reserved (it collides with Ralphy's command vocabulary) — pick another name";
  const { data, sent, identityReads } = page(t, {
    hash: `#setup=${CODE}`,
    answers: { "POST /api/setup/identity": [[400, reason]] },
  });
  await data.init();
  data.name = "run";
  await data.continueStep();
  assert.equal(data.nameError(), reason);
  assert.equal(data.stepShown(), true);
  assert.equal(data.stepName(), "Name");
  assert.deepEqual(posts(sent, "POST /api/setup/step"), []);
  assert.deepEqual(identityReads, []);
  // The same step with a name the daemon takes moves on, and the page reads
  // the new name.
  data.name = "kiln";
  await data.continueStep();
  assert.equal(data.error, "");
  assert.deepEqual(
    posts(sent, "POST /api/setup/identity").map((s) => s.body),
    ["name=run&avatar=2", "name=kiln&avatar=2"],
  );
  assert.deepEqual(identityReads, [true]);
  assert.equal(data.step, 2);
});

test("a name of the wrong shape blocks Continue and asks the daemon nothing", async (t) => {
  const { data, sent } = page(t, { hash: `#setup=${CODE}` });
  await data.init();
  const rows = [
    ["has space", "Use only letters, digits and hyphens, with no spaces."],
    ["-kiln", "Put a hyphen only between two letters or digits."],
    ["k".repeat(33), "Use at most 32 characters."],
    ["  ", "Type a name."],
  ];
  for (const [name, problem] of rows) {
    data.name = name;
    assert.equal(data.nameError(), problem, name);
    assert.equal(data.continueBlocked(), true, name);
    await data.continueStep();
  }
  assert.deepEqual(posts(sent, "POST /api/setup/identity"), []);
  data.name = "Paulo-WSL";
  assert.equal(data.nameError(), "");
  assert.equal(data.continueBlocked(), false);
});

test("a code the daemon refuses asks for the code, and the typed code is traded", async (t) => {
  const { data, sent } = page(t, {
    hash: `#setup=${CODE}`,
    answers: { "POST /api/setup/code": [[401, ""]] },
  });
  await data.init();
  assert.equal(data.codeShown(), true);
  assert.notEqual(data.error, "");
  assert.ok(!data.error.includes(CODE), "the error text holds the code");
  data.codeInput = ` ${CODE} `;
  await data.submit();
  assert.equal(data.codeInput, "");
  assert.equal(data.stepShown(), true);
  assert.equal(posts(sent, "POST /api/setup/code").at(-1).body, `code=${CODE}`);
});

// pin: the page's avatars are the daemon's, in its order — the form posts an
// index into the daemon's list, and no run of the page reads the Rust list.
test("the setup page offers the daemon's avatars in the daemon's order", () => {
  const rust = readFileSync(join(import.meta.dirname, "../src/identity.rs"), "utf8");
  const list = /pub const AVATARS: &\[&str\] = &\[([^\]]*)\]/u.exec(rust);
  assert.ok(list, "identity.rs has no AVATARS list: update this pin");
  const avatars = [...list[1].matchAll(/"([^"]+)"/gu)].map((m) => m[1]);
  assert.deepEqual(SETUP_AVATARS, avatars);
});

// pin: every binding of the setup page names a member of wbSetup —
// node runs no Alpine over the markup, so only its text shows the names.
test("the setup page markup reads only members of its component", (t) => {
  const { data } = page(t);
  const markup = partMarkup(PART);
  assert.match(markup, /x-data="wbSetup"/u);
  for (const [, attr, value] of markup.matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)) {
    if (attr === "x-data" || attr === "x-for" || attr === ":key") continue;
    for (const n of bindingNames(value)) {
      if (!n.startsWith("$") && !["i", "a", "p", "t"].includes(n)) {
        assert.ok(n in data, `${attr}="${value}" reads ${n}`);
      }
    }
  }
});
