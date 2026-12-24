// Unit tests for the setup page on the setup gate (assets/ui/wb-setup.ts,
// assets/ui/wb-setup-security.ts): while the login is required and not armed,
// step 2 arms it, the page shows the login, and the setup goes on after it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { swapFetch } from "./harness.mjs";
import { forgetSetupCode } from "../assets/ui/wb-setup-code.ts";
import { gateHolds } from "../assets/ui/wb-setup-security.ts";
import { wbSetup } from "../assets/ui/wb-setup.ts";

const CODE = "fedcba9876543210fedcba9876543210";
const URI = "otpauth://totp/Ralphy?secret=JBSWY3DPEHPK3PXP&issuer=Ralphy";
const PENDING = {
  status: "pending",
  steps: { name: "done", security: "open", project: "open", agent: "open" },
};

const settle = () =>
  new Promise((resolve) => {
    setTimeout(resolve, 0);
  });

// A gated daemon: `GET /api/setup` says `gate: true`. Each route answers its
// row of `table`, a list of `[status, body]` taken in order; the last one stays.
function gatedDaemon(t, table = {}) {
  const rows = {
    "POST /api/setup/code": [[200, PENDING]],
    "GET /api/setup": [[200, { ...PENDING, gate: true }]],
    "GET /api/identity": [[200, { name: "forge", avatar: "🦊" }]],
    "POST /api/setup/step": [[200, PENDING]],
    "GET /api/repos": [[200, []]],
    "POST /api/security/password": [[200, { password_set: true }]],
    "POST /api/security/totp/enroll": [[200, { uri: URI, newly_minted: true }]],
    "POST /api/security/totp/confirm": [[200, { confirmed: true }]],
    ...table,
  };
  const log = [];
  swapFetch(t, (url, init) => {
    const key = `${init.method} ${url}`;
    log.push({ key, body: init.body });
    const row = rows[key] ?? [[404, ""]];
    const [status, body] = row.length > 1 ? row.shift() : row[0];
    return Promise.resolve({
      ok: status >= 200 && status < 300,
      status,
      json: () => Promise.resolve(body),
      text: () => Promise.resolve(typeof body === "string" ? body : JSON.stringify(body)),
    });
  });
  return log;
}

// The setup page opened by its link over `gatedDaemon`, with the window's
// listeners kept so a test can send `workbench:logged-in`.
async function openGated(t, table) {
  const kept = ["window", "document"].map((n) => [
    n,
    Object.getOwnPropertyDescriptor(globalThis, n),
  ]);
  t.after(() => {
    for (const [n, d] of kept) {
      if (d) Object.defineProperty(globalThis, n, d);
      else delete globalThis[n];
    }
  });
  forgetSetupCode();
  const heard = {};
  globalThis.window = {
    location: { hash: `#setup=${CODE}`, pathname: "/", search: "" },
    history: { state: null, replaceState() {} },
    addEventListener: (type, fn) => (heard[type] ??= []).push(fn),
    dispatchEvent() {},
  };
  globalThis.document = { visibilityState: "visible", body: { classList: { toggle() {} } } };
  const log = gatedDaemon(t, table);
  const logOffs = [];
  const data = wbSetup();
  data.$store = {
    connection: {
      identityMark: () => "🤖",
      loadIdentity: () => Promise.resolve(),
      securityChanged() {},
      logOff: () => {
        logOffs.push(true);
        return Promise.resolve();
      },
      probeSession: () => Promise.resolve(),
    },
  };
  await data.init();
  const send = async (type) => {
    for (const fn of heard[type] ?? []) fn({ type });
    for (let i = 0; i < 10; i++) await settle();
  };
  return { data, log, logOffs, send };
}

async function armBoth(data) {
  await data.showQr();
  data.security.password = "correct horse";
  data.security.confirm = "correct horse";
  data.security.code = "123456";
  await data.continueStep();
}

test("on the setup gate the security step has no skip and no No login", async (t) => {
  const { data } = await openGated(t);
  assert.equal(data.step, 2);
  assert.equal(data.skipShown(), false);
  assert.equal(data.noLoginShown(), false);
});

test("on the setup gate a security step skipped before is asked again", async (t) => {
  const steps = { name: "done", security: "skipped", project: "done", agent: "open" };
  const table = { "GET /api/setup": [[200, { ...PENDING, steps, gate: true }]] };
  const { data } = await openGated(t, { ...table, "POST /api/setup/code": [[200, { ...PENDING, steps }]] });
  assert.equal(data.step, 2);
});

test("on the setup gate a finish the daemon refuses says why and keeps the page open", async (t) => {
  const reason = "This computer needs a login. Add the authenticator app first.";
  const { data } = await openGated(t, { "POST /api/setup/finish": [[409, { message: reason }]] });
  await data.finish();
  assert.equal(data.error, reason);
  assert.equal(data.pageShown(), true);
});

test("on the setup gate the 6th digit waits for Continue, which sets the password first", async (t) => {
  const { data, log } = await openGated(t);
  await data.showQr();
  data.security.code = "123456";
  await data.codeTyped();
  assert.ok(!log.some((s) => s.key === "POST /api/security/totp/confirm"));
  assert.equal(data.totpSet(), false);
});

test("on the setup gate the code login is picked", async (t) => {
  const { data } = await openGated(t);
  assert.equal(data.security.login, "code");
  assert.equal(data.codeChosen(), true);
  await armBoth(data);
  assert.equal(data.security.login, "code");
});

test("on the setup gate the password is set before the authenticator", async (t) => {
  // The password change ends the setup cookie: the confirm is refused once.
  const { data, log } = await openGated(t, {
    "GET /api/setup": [
      [200, { ...PENDING, gate: true }],
      [401, ""],
      [200, { ...PENDING, gate: true }],
    ],
  });
  await armBoth(data);
  const keys = log.map((s) => s.key);
  const password = keys.indexOf("POST /api/security/password");
  const confirm = keys.indexOf("POST /api/security/totp/confirm");
  assert.ok(password >= 0 && confirm > password, `order: ${keys.join(", ")}`);
  const traded = keys.slice(password, confirm).filter((k) => k === "POST /api/setup/code");
  assert.equal(traded.length, 1, `the code is traded again before the confirm: ${keys}`);
  assert.equal(data.error, "");
});

test("after the sign-in the setup goes on at step 3", async (t) => {
  // The login ends the setup cookie: the first step post after it is refused.
  const { data, log, logOffs, send } = await openGated(t, {
    "POST /api/setup/step": [
      [401, "login required"],
      [200, PENDING],
    ],
  });
  await armBoth(data);
  assert.deepEqual(logOffs, [true], "the page shows the login");
  assert.equal(data.pageShown(), false);
  assert.ok(
    !log.some((s) => s.key === "POST /api/setup/step"),
    "a step was posted before the login",
  );
  const before = log.length;
  await send("workbench:logged-in");
  const after = log.slice(before);
  assert.equal(after.filter((s) => s.key === "POST /api/setup/code").length, 1);
  assert.equal(
    after.filter((s) => s.key === "POST /api/setup/step").at(-1)?.body,
    "step=security&outcome=done",
  );
  assert.equal(data.step, 3);
  assert.equal(data.projectShown(), true);
});

test("a refusal of the setup gate is read by its catalog code", async (t) => {
  const refusal = { status: "error", message: "m", failure: { code: "setup-code-required" } };
  gatedDaemon(t, {
    "GET /api/setup": [
      [401, refusal],
      [401, "login required"],
    ],
  });
  assert.equal(await gateHolds(), true, "the gate refusal");
  assert.equal(await gateHolds(), false, "another refusal");
});
