// Unit tests for `toggleRequireLogin` in assets/ui/wb-security-dialog.ts: the
// switch that puts the login gate on or off. They are here, not in
// wb-security-dialog.test.mjs, so a change of the dialog's markup and a change
// of this switch never edit one file.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent, swapFetch } from "./harness.mjs";

// The reply of `GET /api/security/state` for the security fact `s`.
const stateReply = (s, kept = null) => ({
  token_set: true, password_set: s.passwordSet ?? false, totp_enrolled: s.totpEnrolled, require_login: s.requireLogin,
  remote_images: false, web_content: false, app_removal_locks_out: false, login_kept_by: kept,
});

// The dialog on the page of the harness, with a `fetch` that records each
// request and a login screen that records its calls. `enrolled` says whether a
// TOTP seed is armed, `unreachable` makes `fetch` throw, and `shown` is a
// message of the switch already shown before the toggle.
async function toggle({ enrolled, requireLogin, ok = true, code = "", unreachable = false, shown = "" }) {
  const { scope, shell } = loadComponent("wbSecurityDialog", { magics: { $nextTick: (fn) => fn() } });
  const connection = shell.$store.connection;
  connection.securityChanged({ totpEnrolled: enrolled, requireLogin });
  const calls = [];
  connection.logOff = () => Promise.resolve(calls.push("log-off"));
  connection.probeSession = () => Promise.resolve(calls.push("probe"));
  scope.askFreshCode = () => Promise.resolve(code);
  const requests = [];
  const real = globalThis.fetch;
  globalThis.fetch = (url, init) => { // own: toggle runs once per row of a loop; each swap ends before the next
    if (url === "/api/security/state") {
      return Promise.resolve(Response.json(stateReply({ totpEnrolled: enrolled, requireLogin })));
    }
    requests.push([url, init.body]);
    if (unreachable) throw new TypeError("Failed to fetch");
    return Promise.resolve({ ok, status: ok ? 200 : 401, headers: { get: () => null } });
  };
  const box = { checked: requireLogin };
  scope.securityOpen = true;
  scope.securityForm.requireLoginError = shown;
  try {
    await scope.toggleRequireLogin({ target: box });
  } finally {
    globalThis.fetch = real; // own: the restore of the swap above
  }
  return { scope, connection, box, calls, requests };
}

test("turning login on with no TOTP seed is refused locally and unticks the box", async () => {
  const t = await toggle({ enrolled: false, requireLogin: false });
  assert.deepEqual(t.requests, [], "nothing is posted");
  assert.equal(t.connection.security.requireLogin, false);
  assert.equal(t.box.checked, false);
  assert.equal(t.scope.securityForm.requireLoginError, "Add the authenticator app first.");
  t.scope.closeSecurity();
  assert.equal(t.scope.securityForm.requireLoginError, "", "closing the dialog clears the message");
});

test("turning login on sets the policy, closes the dialog and logs off", async () => {
  const t = await toggle({ enrolled: true, requireLogin: false });
  assert.deepEqual(t.requests, [["/api/security/require-login", "enable=true"]]);
  assert.equal(t.connection.security.requireLogin, true);
  assert.equal(t.connection.security.policy, "session");
  assert.equal(t.box.checked, true);
  assert.equal(t.scope.securityOpen, false);
  assert.deepEqual(t.calls, ["log-off"]);
});

test("a cancelled code re-ticks the box and posts nothing", async () => {
  const t = await toggle({ enrolled: true, requireLogin: true, code: null });
  assert.deepEqual(t.requests, []);
  assert.equal(t.connection.security.requireLogin, true);
  assert.equal(t.box.checked, true);
});

test("turning login off posts the code and asks the daemon who is signed in", async () => {
  const t = await toggle({ enrolled: true, requireLogin: true, code: "123456", shown: "An old message." });
  assert.deepEqual(t.requests, [["/api/security/require-login", "enable=false&code=123456"]]);
  assert.equal(t.connection.security.requireLogin, false);
  assert.equal(t.box.checked, false);
  assert.deepEqual(t.calls, ["probe"]);
  assert.equal(t.scope.securityForm.requireLoginError, "", "a new toggle clears the old message");
});

// A refusal to turn login off is a step-up refusal; every other failure is
// said under the switch.
test("a refused or failed request leaves the setting as it was and says why", async () => {
  const rejected = "Code rejected. Enter the current code from your authenticator app.";
  const unreachable = "Cannot reach the daemon. Try again.";
  // (case, toggle options, stepUpError, requireLoginError)
  const rows = [
    ["turning off is refused", { requireLogin: true, code: "123456", ok: false }, rejected, ""],
    ["turning on is refused", { requireLogin: false, ok: false }, "", "The daemon refused (401)."],
    ["turning off cannot reach the daemon", { requireLogin: true, code: "123456", unreachable: true }, "", unreachable],
    ["turning on cannot reach the daemon", { requireLogin: false, unreachable: true }, "", unreachable],
  ];
  for (const [name, opts, stepUpError, requireLoginError] of rows) {
    const t = await toggle({ enrolled: true, ...opts });
    assert.equal(t.requests.length, 1, name);
    assert.equal(t.connection.security.requireLogin, opts.requireLogin, name);
    assert.equal(t.box.checked, opts.requireLogin, name);
    assert.deepEqual(t.calls, [], `${name}: no log off, no session probe`);
    assert.equal(t.scope.securityForm.stepUpError, stepUpError, name);
    assert.equal(t.scope.securityForm.requireLoginError, requireLoginError, name);
  }
});

// The Login card: two segments over the same gate. The card says who can open
// Ralphy now, and `keptBy` is what the daemon says keeps the login on.
function card(security, keptBy = null) {
  const { scope, shell } = loadComponent("wbSecurityDialog", { magics: { $nextTick: (fn) => fn() } });
  shell.$store.connection.securityChanged(security);
  scope.loginKeptBy = keptBy;
  const toggles = [];
  scope.toggleRequireLogin = () => Promise.resolve(toggles.push("toggle"));
  return { scope, toggles };
}

test("the Login card says who can open Ralphy and which choice is on", () => {
  const rows = [
    // (case, security, note start, login on, what keeps it on). A linked app stays
    // on screen with the login off, because its code is still asked.
    ["no app", { policy: "localhost", requireLogin: false, totpEnrolled: false }, "Anyone", false, null],
    ["app, no login", { policy: "localhost", requireLogin: false, totpEnrolled: true }, "Anyone", false, null],
    ["login on", { policy: "session", requireLogin: true, totpEnrolled: true }, "Every browser", true, null],
    ["network", { policy: "session", requireLogin: false, totpEnrolled: true }, "Ralphy asks", true, "access-token"],
    ["network, asked too", { policy: "session", requireLogin: true, totpEnrolled: true }, "Ralphy asks", true, "access-token"],
    ["public name", { policy: "session", requireLogin: true, totpEnrolled: true }, "Ralphy has a public", true, "public-name"],
  ];
  for (const [name, security, note, on, keptBy] of rows) {
    const { scope } = card(security, keptBy);
    assert.ok(scope.loginNote().startsWith(note), `${name}: ${scope.loginNote()}`);
    assert.equal(scope.loginPressed(true), on, name);
    assert.equal(scope.loginPressed(false), !on, name);
    assert.equal(scope.loginSegClass(on), "on", name);
    assert.equal(scope.loginOffLocked(), keptBy !== null, name);
    assert.equal(scope.passwordShown(), on, `${name}: the password needs the login`);
    assert.equal(scope.appShown(), security.totpEnrolled, `${name}: the app`);
  }
});

test("removing the app shows Off, and adding it again can turn the login on", async (t) => {
  const { scope, shell } = loadComponent("wbSecurityDialog", { magics: { $nextTick: (fn) => fn() } });
  const connection = shell.$store.connection;
  connection.securityChanged({ policy: "session", requireLogin: true, totpEnrolled: true });
  connection.probeSession = () => Promise.resolve(connection.securityChanged({ policy: "localhost" }));
  shell.$store.modals.askConfirm = () => Promise.resolve(true);
  scope.askFreshCode = () => Promise.resolve("123456");
  swapFetch(t, () => Promise.resolve({ ok: true, status: 200 }));
  await scope.revokeTotp();
  assert.equal(scope.loginPressed(false), true);
  connection.securityChanged({ totpEnrolled: true });
  const toggles = [];
  scope.toggleRequireLogin = () => Promise.resolve(toggles.push("toggle"));
  await scope.chooseLogin(true);
  assert.deepEqual(toggles, ["toggle"]);
});

test("a segment changes the gate only when it is not the one on", async () => {
  const off = card({ policy: "localhost", requireLogin: false, totpEnrolled: true });
  await off.scope.chooseLogin(false);
  assert.deepEqual(off.toggles, [], "Off is already the choice");
  await off.scope.chooseLogin(true);
  assert.deepEqual(off.toggles, ["toggle"]);
  const network = card({ policy: "session", requireLogin: true, totpEnrolled: true }, "access-token");
  await network.scope.chooseLogin(false);
  assert.deepEqual(network.toggles, [], "the network login cannot be lifted here");
});

// The dialog with the login off and no app, over a daemon that answers each
// route of `replies` (a status, or 200) and records the routes asked.
function offDialog(t, replies = {}) {
  const { scope, shell } = loadComponent("wbSecurityDialog", { magics: { $nextTick: (fn) => fn() } });
  const connection = shell.$store.connection;
  connection.securityChanged({ policy: "localhost", requireLogin: false, totpEnrolled: false });
  connection.logOff = () => Promise.resolve();
  scope.securityOpen = true;
  const asked = [];
  swapFetch(t, (url) => {
    asked.push(url.replace("/api/security/", ""));
    const body = { uri: "otpauth://totp/Ralphy?secret=ABC&issuer=Ralphy", confirmed: true };
    return Promise.resolve(Response.json(body, { status: replies[url] ?? 200 }));
  });
  return { scope, connection, asked };
}

test("On with no app opens the setup, and the code from the app turns the login on", async (t) => {
  const { scope, connection, asked } = offDialog(t);
  await scope.chooseLogin(true);
  assert.equal(scope.securityForm.secret, "ABC");
  assert.equal(scope.loginPressed(true), true, "the card shows the choice");
  assert.equal(scope.appShown(), false);
  assert.equal(scope.passwordShown(), false);
  assert.equal(connection.security.requireLogin, false, "the login is still off");
  scope.securityForm.confirmCode = "123456";
  await scope.confirmTotp();
  assert.deepEqual(asked, ["totp/enroll", "totp/confirm", "require-login"]);
  assert.equal(connection.security.requireLogin, true);
  assert.equal(scope.securityOpen, false);
});

test("Off during the setup drops it and leaves the login off", async (t) => {
  const { scope, connection, asked } = offDialog(t);
  await scope.chooseLogin(true);
  await scope.chooseLogin(false);
  assert.deepEqual(asked, ["totp/enroll", "totp/revoke"]);
  assert.equal(scope.loginPressed(false), true);
  assert.equal(connection.security.requireLogin, false);
});

test("a setup that cannot start says why and stays Off", async (t) => {
  const { scope } = offDialog(t, { "/api/security/totp/enroll": 500 });
  await scope.chooseLogin(true);
  assert.equal(scope.securityForm.requireLoginError, "The daemon refused (500).");
  assert.equal(scope.loginPressed(false), true);
});

test("the password fields open on a click, and closing the dialog empties them", (t) => {
  const { scope, connection } = offDialog(t);
  assert.equal(scope.securityForm.passwordOpen, false);
  assert.equal(scope.passwordActionText(), "Add password");
  connection.securityChanged({ passwordSet: true });
  assert.equal(scope.passwordActionText(), "Change");
  scope.openPassword();
  assert.equal(scope.securityForm.passwordOpen, true);
  scope.securityForm.passwordDraft = "pw";
  scope.closeSecurity();
  assert.equal(scope.securityForm.passwordOpen, false);
  assert.equal(scope.securityForm.passwordDraft, "");
});

// The dialog of a daemon that answers a change with `reply`, or with nothing
// when `reply` is null. `steps` records, in order, what the person is asked
// and what happens.
function actingDialog(t, security, reply, yes = true) {
  const { scope, shell } = loadComponent("wbSecurityDialog", { magics: { $nextTick: (fn) => fn() } });
  const { connection, modals } = shell.$store;
  connection.securityChanged(security);
  const steps = [];
  modals.askConfirm = ({ message }) => {
    steps.push(message);
    return Promise.resolve(yes);
  };
  scope.askFreshCode = () => {
    steps.push("code");
    return Promise.resolve("123456");
  };
  connection.logOff = () => Promise.resolve(steps.push("log-off"));
  connection.probeSession = () => Promise.resolve(steps.push("probe"));
  swapFetch(t, (url) => {
    if (url === "/api/security/state") return Promise.resolve(Response.json(stateReply(security)));
    steps.push(url.replace("/api/security/", ""));
    return reply === null
      ? Promise.reject(new TypeError("no network"))
      : Promise.resolve(Response.json(reply.body ?? {}, { status: reply.status ?? 200, headers: reply.headers ?? {} }));
  });
  scope.securityOpen = true;
  scope.stateRead = true;
  return { scope, connection, steps };
}

const LOGIN_ON = { policy: "session", requireLogin: true, totpEnrolled: true, passwordSet: false };
const LOGIN_OFF = { policy: "localhost", requireLogin: false, totpEnrolled: true, passwordSet: false };

test("removing the app says who can open Ralphy after it, before the code is asked", async (t) => {
  const remedy = "To open it again, run “ralphy daemon setup”, then “ralphy daemon restart”, on the computer that runs Ralphy. For a Ralphy in WSL, run them in WSL.";
  const rows = [
    // (case, security, the browser loses access, the question, what follows)
    ["locked out", LOGIN_ON, true, `The login turns off, and no browser can open Ralphy. ${remedy}`, []],
    ["login on", LOGIN_ON, false, "The login turns off. Anyone who uses this computer can open Ralphy.", ["probe"]],
    ["login off", LOGIN_OFF, false, "To turn the login on later, you must add an app again.", ["probe"]],
  ];
  for (const [name, security, locksOut, question, after] of rows) {
    const { scope, connection, steps } = actingDialog(t, security, {});
    scope.appRemovalLocksOut = locksOut;
    await scope.revokeTotp();
    assert.deepEqual(steps, [question, "code", "totp/revoke", ...after], name);
    assert.equal(connection.security.totpEnrolled, false, name);
    assert.equal(scope.stateRead, !locksOut, `${name}: a browser with no access shows no control`);
    const now = locksOut ? `This browser has no access to Ralphy now. ${remedy}` : "";
    assert.equal(scope.stateError, now, name);
  }
  const no = actingDialog(t, LOGIN_ON, {}, false);
  await no.scope.revokeTotp();
  assert.equal(no.steps.length, 1, "a no asks no code and sends nothing");
  assert.equal(no.connection.security.totpEnrolled, true);
});

test("a public name keeps the app, and the dialog says so before it asks anything", async (t) => {
  const { scope, connection, steps } = actingDialog(t, LOGIN_ON, {});
  scope.loginKeptBy = "public-name";
  await scope.revokeTotp();
  assert.deepEqual(steps, []);
  assert.match(scope.securityForm.stepUpError, /ralphy daemon install --no-allowed-host/u);
  assert.equal(connection.security.totpEnrolled, true);
});

test("a changed or removed password goes to the login page only where there is a login", async (t) => {
  for (const [act, passwordSet] of [["savePassword", true], ["clearPassword", false]]) {
    for (const [security, open, after] of [
      [LOGIN_ON, false, ["log-off", "probe"]],
      [LOGIN_OFF, true, []],
    ]) {
      const { scope, connection, steps } = actingDialog(t, security, { body: { password_set: passwordSet } });
      connection.securityChanged({ passwordSet: true });
      assert.equal(scope.passwordEndsLogins(), !open, "the warning shows only with a login");
      scope.openPassword();
      Object.assign(scope.securityForm, { passwordCurrent: "old", passwordDraft: "new", passwordConfirm: "new" });
      await scope[act]();
      assert.deepEqual(steps, ["password", ...after], act);
      assert.equal(connection.security.passwordSet, passwordSet, act);
      assert.equal(scope.securityOpen, open, act);
      assert.equal(scope.securityForm.passwordOpen, false, act);
    }
  }
});

test("a change that gets no answer says so and changes nothing", async (t) => {
  for (const act of ["revokeTotp", "savePassword", "clearPassword", "remintToken"]) {
    const { scope, connection, steps } = actingDialog(t, { ...LOGIN_ON, passwordSet: true }, null);
    Object.assign(scope.securityForm, { passwordCurrent: "old", passwordDraft: "new", passwordConfirm: "new" });
    await scope[act]();
    assert.equal(scope.securityForm.stepUpError, "The daemon did not answer. Try again.", act);
    assert.ok(!steps.includes("log-off"), act);
    const { totpEnrolled, passwordSet } = connection.security;
    assert.deepEqual([totpEnrolled, passwordSet, scope.securityOpen], [true, true, true], act);
  }
});

test("the setup says Wrong code only when the daemon refused the code", async (t) => {
  const rows = [
    [{ body: { confirmed: false } }, "Wrong code. Enter the current code from your authenticator app."],
    [{ status: 500 }, "The daemon refused (500)."],
    [{ status: 401 }, "The daemon refused (401)."],
    [{ status: 429, headers: { "Retry-After": "17" } }, "Too many attempts — wait 17 s and try again."],
  ];
  for (const [reply, said] of rows) {
    const { scope, connection } = actingDialog(t, { ...LOGIN_OFF, totpEnrolled: false }, reply);
    scope.securityForm.confirmCode = "123456";
    await scope.confirmTotp();
    assert.equal(scope.securityForm.totpError, said);
    assert.equal(connection.security.totpEnrolled, false);
  }
});
