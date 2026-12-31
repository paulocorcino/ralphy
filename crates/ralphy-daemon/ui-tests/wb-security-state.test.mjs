// Unit tests for assets/ui/wb-security-state.ts: the state read of the Security
// dialog, over the real component and the real store `connection`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent, swapFetch } from "./harness.mjs";

const READ = {
  token_set: true, password_set: true, totp_enrolled: true, require_login: true,
  remote_images: false, web_content: false, app_removal_locks_out: false, login_kept_by: null,
};
const SESSION = { authed: false, password: true, policy: "session", plain_http: false };

// The dialog over a daemon that answers a route with `replies[url]()`; every
// other route is refused with a 401.
function dialogOver(t, replies) {
  const { scope, shell } = loadComponent("wbSecurityDialog", { magics: { $nextTick: (fn) => fn() } });
  swapFetch(t, (url) => replies[url]?.() ?? Promise.resolve(new Response("", { status: 401 })));
  shell.$store.modals.askConfirm = () => Promise.resolve(true);
  return { scope, connection: shell.$store.connection };
}

const json = (body) => () => Promise.resolve(Response.json(body));

test("each opening waits for its own read, and a late reply of an earlier one is dropped", async (t) => {
  const waiting = [];
  const replies = { "/api/security/state": () => new Promise((resolve) => { waiting.push(resolve); }) };
  const { scope, connection } = dialogOver(t, replies);
  const first = scope.openSecurity();
  waiting[0](Response.json(READ));
  await first;
  assert.equal(scope.stateRead, true);
  scope.closeSecurity();

  const second = scope.openSecurity();
  assert.equal(scope.stateRead, false, "the values of the last opening do not show");
  assert.equal(scope.stateLoading(), true);
  scope.closeSecurity();
  const third = scope.openSecurity();
  waiting[2](Response.json({ ...READ, require_login: false }));
  await third;
  waiting[1](Response.json(READ));
  await second;
  assert.equal(connection.security.requireLogin, false, "the newest read stands");
  assert.equal(scope.stateRead, true);
});

test("the way back stays on screen until the login page or a good read is there", async (t) => {
  const replies = {};
  const { scope, connection } = dialogOver(t, replies);
  const shown = () => /ralphy daemon setup.*ralphy daemon restart/u.test(scope.stateError) && !scope.stateRead;
  await scope.openSecurity();
  assert.equal(shown(), true, "a daemon with no login page refuses both reads");
  await scope.readState();
  assert.equal(shown(), true, "Try again");
  scope.closeSecurity();
  // The daemon is down while the person runs the commands.
  replies["/api/security/state"] = () => Promise.reject(new TypeError("no network"));
  const opened = scope.openSecurity();
  assert.equal(shown(), true, "a new opening");
  await opened;
  assert.equal(shown(), true, "no answer");

  // The daemon is back, with its login page.
  delete replies["/api/security/state"];
  replies["/api/session"] = json(SESSION);
  await scope.readState();
  assert.equal(connection.authed, false, "the login page shows");
  assert.equal(scope.securityOpen, false);
  assert.equal(scope.lockedOut, false);
  replies["/api/security/state"] = json(READ);
  await scope.openSecurity();
  assert.equal(scope.stateRead, true);
  assert.equal(scope.stateError, "");
});

test("a login that ended elsewhere shows the login page, not a wrong code", async (t) => {
  const acts = {
    revokeTotp: "stepUpError",
    remintToken: "stepUpError",
    savePassword: "stepUpError",
    clearPassword: "stepUpError",
    toggleRequireLogin: "stepUpError",
    toggleRemoteImages: "remoteImagesError",
    confirmTotp: "totpError",
  };
  for (const [act, error] of Object.entries(acts)) {
    for (const ended of [true, false]) {
      const replies = ended ? { "/api/session": json(SESSION) } : { "/api/security/state": json(READ) };
      const { scope, connection } = dialogOver(t, replies);
      connection.securityChanged({ passwordSet: true, totpEnrolled: true, requireLogin: true });
      Object.assign(scope, { securityOpen: true, stateRead: true });
      scope.askFreshCode = () => Promise.resolve("123456");
      Object.assign(scope.securityForm, { passwordCurrent: "old", passwordDraft: "new", passwordConfirm: "new" });
      scope.securityForm.confirmCode = "123456";
      await scope[act]();
      assert.equal(connection.authed, !ended, act);
      assert.equal(scope.securityOpen, !ended, act);
      assert.equal(scope.securityForm[error] === "", ended, `${act}: ${scope.securityForm[error]}`);
    }
  }
});
