// Unit tests for step 4 of the setup page and the end of the setup
// (assets/ui/wb-setup-agent.ts): the first agent, finish, "Require login" and
// the console that opens when the page closes.
import { test } from "node:test";
import assert from "node:assert/strict";
import { swapFetch } from "./harness.mjs";
import { forgetSetupCode, setupFetch } from "../assets/ui/wb-setup-code.ts";
import { wbSetup } from "../assets/ui/wb-setup.ts";

const CODE = "0123456789abcdef0123456789abcdef";
const PROJECT = { id: "r1", name: "kiln", project: "kiln", path: "C:/kiln", reachable: true };
const AGENTS = [
  { id: "claude", label: "Claude Code", available: true, reason: null },
  { id: "codex", label: "Codex", available: true, reason: null },
  { id: "gemini", label: "Gemini", available: false, reason: "not installed here" },
];
const NONE = AGENTS.map((a) => ({ ...a, available: false, reason: `${a.id} is not installed` }));
const ALL_DONE = { name: "done", security: "done", project: "done", agent: "open" };

function reply(status, body) {
  const text = typeof body === "string" ? body : JSON.stringify(body ?? "");
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status,
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(text),
  });
}

// The setup page opened on step 4 over a daemon that answers each route from
// `routes`. `calls` lists, in order, what the page asked of the ADE.
async function openOnAgent(t, routes = {}) {
  const saved = ["window", "document", "WBConsole"].map((n) => [
    n,
    Object.getOwnPropertyDescriptor(globalThis, n),
  ]);
  t.after(() => {
    for (const [n, d] of saved) {
      if (d) Object.defineProperty(globalThis, n, d);
      else delete globalThis[n];
    }
  });
  forgetSetupCode();
  globalThis.window = {
    location: { hash: `#setup=${CODE}`, pathname: "/", search: "" },
    history: { state: null, replaceState() {} },
    addEventListener() {},
    dispatchEvent() {},
  };
  globalThis.document = {
    visibilityState: "visible",
    addEventListener() {},
    body: { classList: { toggle() {} } },
  };
  const calls = [];
  globalThis.WBConsole = { open: (o) => calls.push({ console: o }) };
  const state = { status: "pending", steps: ALL_DONE };
  const answers = {
    "POST /api/setup/code": state,
    "GET /api/identity": { name: "forge", avatar: "🦊" },
    "POST /api/setup/step": state,
    "POST /api/setup/finish": { status: "done", steps: ALL_DONE },
    "GET /api/repos": [200, [PROJECT]],
    "GET /api/agents": [200, AGENTS],
    "POST /api/security/require-login": { ok: true },
    ...routes,
  };
  const sent = [];
  swapFetch(t, (url, init) => {
    const key = `${init.method} ${url}`;
    sent.push({ key, body: init.body });
    const a = answers[key];
    return Array.isArray(a) ? reply(a[0], a[1]) : reply(200, a);
  });
  const data = wbSetup();
  data.$store = {
    connection: {
      identityMark: () => "🤖",
      loadIdentity: () => Promise.resolve(),
      securityChanged: () => calls.push("securityChanged"),
      logOff: () => Promise.resolve(calls.push("logOff")),
      probeSession: () => Promise.resolve(calls.push("probeSession")),
    },
    projects: {
      loadRepos: () => Promise.resolve(),
      openSlug: null,
      followOpen(slug) {
        this.openSlug = slug;
        calls.push({ open: slug });
      },
    },
    tabs: { active: "files", activate: (name) => calls.push({ tab: name }) },
  };
  await data.init();
  return { data, sent, calls };
}

const keysOf = (sent) => sent.map((s) => s.key);

test("the agent step shows every agent, the ready ones first, and picks the first", async (t) => {
  const roster = [AGENTS[2], AGENTS[0], AGENTS[1]];
  const { data } = await openOnAgent(t, { "GET /api/agents": [200, roster] });
  assert.equal(data.step, 4);
  const tiles = data.tiles();
  assert.deepEqual(
    tiles.map((tile) => [tile.id, tile.status, tile.locked, tile.tryShown]),
    [
      ["claude", "Ready", false, false],
      ["codex", "Ready", false, false],
      ["gemini", "Not installed", true, true],
    ],
  );
  assert.equal(data.agent, "claude", "the first available agent is picked");
  assert.equal(data.tryNote(), "", "a ready agent needs no note");
  assert.equal(data.missingShown(), true);
  assert.deepEqual(tiles.map((tile) => tile.pressed), [true, false, false]);
  assert.equal(data.continueText(), "Open Claude Code");
  data.pickAgent("codex");
  assert.deepEqual(data.tiles().map((tile) => tile.pressed), [false, true, false]);
  assert.equal(data.continueText(), "Open Codex");
});

test("Try anyway picks an agent that was not found, and its console opens", async (t) => {
  const { data, calls } = await openOnAgent(t);
  data.pickAgent("gemini");
  const gemini = data.tiles().find((tile) => tile.id === "gemini");
  assert.equal(gemini.pressed, true);
  assert.equal(gemini.tryShown, false, "a picked tile offers no Try anyway");
  assert.equal(gemini.status, "Will try", "the tile says the click picked it");
  assert.match(data.tryNote(), /^Ralphy will try to open Gemini, but it did not find it/u);
  assert.equal(data.missingShown(), false, "the note replaces the Try anyway hint");
  assert.equal(data.continueText(), "Open Gemini");
  await data.continueStep();
  assert.deepEqual(calls.at(-1), { console: { repo: "r1", agent: "gemini", checkout: null } });
});

test("with no agent the step shows the roster reasons and the doctor command", async (t) => {
  const { data, sent } = await openOnAgent(t, { "GET /api/agents": [200, NONE] });
  assert.equal(data.agent, "", "nothing is picked");
  assert.ok(data.tiles().every((tile) => tile.locked && tile.tryShown));
  assert.deepEqual(
    data.tiles().map((tile) => tile.reason),
    ["claude is not installed", "codex is not installed", "gemini is not installed"],
  );
  assert.equal(data.continueText(), "Finish");
  assert.match(data.doctorHint(), /ralphy doctor/u);
  assert.equal(data.busy, false, "Finish is enabled");
  await data.continueStep();
  const steps = sent.filter((s) => s.key === "POST /api/setup/step").map((s) => s.body);
  assert.deepEqual(steps, ["step=agent&outcome=skipped"]);
  assert.ok(keysOf(sent).includes("POST /api/setup/finish"));
});

test("finishing posts require login only when the code login was chosen", async (t) => {
  const off = await openOnAgent(t);
  await off.data.continueStep();
  assert.ok(keysOf(off.sent).includes("POST /api/setup/finish"));
  assert.ok(!keysOf(off.sent).includes("POST /api/security/require-login"));

  const on = await openOnAgent(t);
  on.data.security.login = "code";
  await on.data.continueStep();
  const keys = keysOf(on.sent);
  const finish = keys.indexOf("POST /api/setup/finish");
  const login = keys.indexOf("POST /api/security/require-login");
  assert.ok(finish >= 0 && login > finish, `order: ${keys.join(", ")}`);
  assert.equal(keys.filter((k) => k === "POST /api/security/require-login").length, 1);
  assert.equal(on.sent[login].body, "enable=true");
  assert.ok(on.calls.includes("logOff"), "the ADE shows its login");
  const reread = on.calls.indexOf("probeSession");
  assert.ok(reread > on.calls.indexOf("logOff"), "the login reads again if it asks for a password");
});

test("finishing opens the project and the chosen agent console", async (t) => {
  const { data, sent, calls } = await openOnAgent(t);
  data.agent = "codex";
  await data.continueStep();
  assert.equal(data.view, "closed");
  const steps = sent.filter((s) => s.key === "POST /api/setup/step").map((s) => s.body);
  assert.deepEqual(steps, ["step=agent&outcome=done"]);
  assert.deepEqual(calls, [
    { open: "r1" },
    { tab: "consoles" },
    { console: { repo: "r1", agent: "codex", checkout: null } },
  ]);
});

test("skipping the agent step finishes without a console", async (t) => {
  const { data, calls } = await openOnAgent(t);
  await data.skipStep();
  assert.equal(data.view, "closed");
  assert.ok(!calls.some((c) => c.console), "a console opened");
});

test("a refused require login keeps the page open with the error and opens nothing", async (t) => {
  const { data, calls, sent } = await openOnAgent(t, {
    "POST /api/security/require-login": [500, "no"],
  });
  data.security.login = "code";
  await data.continueStep();
  assert.equal(data.view, "step");
  assert.notEqual(data.error, "");
  assert.ok(!calls.some((c) => c.console || c === "logOff"), "the ADE moved on");
  const finishes = () => keysOf(sent).filter((k) => k === "POST /api/setup/finish").length;
  assert.equal(finishes(), 1);
  await data.continueStep();
  assert.equal(finishes(), 1, "the retry asks the daemon to finish again");
});

test("the kept setup code is forgotten after finish", async (t) => {
  const { data, sent } = await openOnAgent(t, { "GET /api/setup": [401, ""] });
  await data.continueStep();
  assert.equal(data.view, "closed");
  await setupFetch("GET /api/setup");
  const trades = keysOf(sent).filter((k) => k === "POST /api/setup/code").length;
  assert.equal(trades, 1, "the code was traded again");
});
