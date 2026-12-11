// Unit tests for steps 2 and 3 of the setup page (assets/ui/wb-setup-security.ts,
// assets/ui/wb-setup-project.ts): the login factors and the first project.
import { test } from "node:test";
import assert from "node:assert/strict";
import { swapFetch } from "./harness.mjs";
import { forgetSetupCode } from "../assets/ui/wb-setup-code.ts";
import { wbSetup } from "../assets/ui/wb-setup.ts";

const CODE = "0123456789abcdef0123456789abcdef";
const PROJECT = { id: "r1", name: "kiln", project: "kiln", path: "C:/kiln", reachable: true };
const URI = "otpauth://totp/Ralphy?secret=JBSWY3DPEHPK3PXP&issuer=Ralphy";

function state(steps) {
  const open = { name: "open", security: "open", project: "open", agent: "open" };
  return { status: "pending", steps: { ...open, ...steps } };
}

function reply(status, body) {
  const text = typeof body === "string" ? body : JSON.stringify(body ?? "");
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status,
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(text),
  });
}

// The setup page opened with a setup link, over a daemon that answers each
// route from `routes` (a body, or `[status, body]`). The page opens on the
// first step not done of `steps`.
async function openOn(t, steps, routes = {}) {
  const saved = ["window", "document"].map((n) => [n, Object.getOwnPropertyDescriptor(globalThis, n)]);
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
  const answers = {
    "POST /api/setup/code": state(steps),
    "GET /api/identity": { name: "forge", avatar: "🦊" },
    "POST /api/setup/step": state(steps),
    "GET /api/repos": [],
    "POST /api/security/password": { password_set: true },
    "POST /api/security/totp/enroll": { uri: URI, newly_minted: true },
    "POST /api/security/totp/confirm": { confirmed: true },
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
  data.$store = { connection: { identityMark: () => "🤖", loadIdentity: () => Promise.resolve() } };
  await data.init();
  return { data, sent };
}

const stepPosts = (sent) =>
  sent.filter((s) => s.key === "POST /api/setup/step").map((s) => s.body);

test("the setup starts at the first step not done", async (t) => {
  const { data } = await openOn(t, { name: "done" });
  assert.equal(data.step, 2);
  assert.equal(data.stepName(), "Security");
  const second = await openOn(t, { name: "skipped", security: "done", project: "done" });
  assert.equal(second.data.step, 4);
});

test("the project step is skipped when a project exists", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" }, { "GET /api/repos": [200, [PROJECT]] });
  data.skipPassword();
  data.skipTotp();
  await data.continueStep();
  assert.equal(data.step, 4);
  assert.deepEqual(stepPosts(sent), ["step=security&outcome=skipped", "step=project&outcome=done"]);
});

test("require login is off by default", async (t) => {
  const { data } = await openOn(t, { name: "done" });
  assert.equal(data.requireLogin, false);
});

test("skipping both factors records the security step as skipped", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.skipPassword();
  await data.continueStep();
  assert.notEqual(data.error, "", "the authenticator app is still open");
  assert.deepEqual(stepPosts(sent), []);
  data.skipTotp();
  await data.continueStep();
  assert.deepEqual(stepPosts(sent), ["step=security&outcome=skipped"]);
  assert.equal(data.step, 3);
  assert.ok(!sent.some((s) => s.key.includes("/api/security/")), "a skip changed the login");
});

test("the password is set before the authenticator", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  await data.showQr();
  assert.equal(data.security.qrHtml.length > 0, true);
  data.security.password = "correct horse";
  data.security.confirm = "correct horse";
  data.security.code = "123456";
  await data.continueStep();
  const keys = sent.map((s) => s.key);
  const password = keys.indexOf("POST /api/security/password");
  const confirm = keys.indexOf("POST /api/security/totp/confirm");
  assert.ok(password >= 0 && confirm > password, `order: ${keys.join(", ")}`);
  assert.deepEqual(stepPosts(sent), ["step=security&outcome=done"]);
  assert.equal(data.step, 3);
});

test("a wrong authenticator code keeps the step open and the password is not set twice", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" }, {
    "POST /api/security/totp/confirm": { confirmed: false },
  });
  await data.showQr();
  data.security.password = "correct horse";
  data.security.confirm = "correct horse";
  data.security.code = "000000";
  await data.continueStep();
  assert.notEqual(data.error, "");
  assert.equal(data.step, 2);
  assert.deepEqual(stepPosts(sent), []);
  await data.continueStep();
  assert.equal(sent.filter((s) => s.key === "POST /api/security/password").length, 1);
});

test("two different passwords are not sent", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.skipTotp();
  data.security.password = "one";
  data.security.confirm = "two";
  await data.continueStep();
  assert.notEqual(data.error, "");
  assert.ok(!sent.some((s) => s.key === "POST /api/security/password"));
});

test("the project step asks for a project before it goes on", async (t) => {
  const { data, sent } = await openOn(t, { name: "done", security: "done" });
  assert.equal(data.step, 3);
  await data.continueStep();
  assert.notEqual(data.error, "");
  assert.equal(data.step, 3);
  assert.deepEqual(stepPosts(sent), []);
  await data.skipStep();
  assert.deepEqual(stepPosts(sent), ["step=project&outcome=skipped"]);
  assert.equal(data.step, 4);
});

test("a password of only spaces is refused like an empty one", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.skipTotp();
  data.security.password = "   ";
  data.security.confirm = "   ";
  await data.continueStep();
  assert.notEqual(data.error, "");
  assert.equal(data.step, 2);
  assert.ok(!sent.some((s) => s.key === "POST /api/security/password"));
});

test("a password the daemon did not set is not recorded as done", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" }, {
    "POST /api/security/password": { password_set: false },
  });
  data.skipTotp();
  data.security.password = "correct horse";
  data.security.confirm = "correct horse";
  await data.continueStep();
  assert.notEqual(data.error, "");
  assert.equal(data.security.passwordSet, false);
  assert.deepEqual(stepPosts(sent), []);
});

test("one factor set is enough for the security step to be done", async (t) => {
  const pw = await openOn(t, { name: "done" });
  pw.data.skipTotp();
  pw.data.security.password = "correct horse";
  pw.data.security.confirm = "correct horse";
  await pw.data.continueStep();
  assert.deepEqual(stepPosts(pw.sent), ["step=security&outcome=done"]);

  const totp = await openOn(t, { name: "done" });
  totp.data.skipPassword();
  await totp.data.showQr();
  totp.data.security.code = "123456";
  await totp.data.continueStep();
  assert.deepEqual(stepPosts(totp.sent), ["step=security&outcome=done"]);
});
