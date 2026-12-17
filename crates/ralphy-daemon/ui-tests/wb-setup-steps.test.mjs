// Unit tests for steps 2 and 3 of the setup page (assets/ui/wb-setup-security.ts,
// assets/ui/wb-setup-project.ts): the login factors and the first project.
import { test } from "node:test";
import assert from "node:assert/strict";
import { swapFetch } from "./harness.mjs";
import { forgetSetupCode } from "../assets/ui/wb-setup-code.ts";
import { wbSetup } from "../assets/ui/wb-setup.ts";
import { addedProjects } from "../assets/ui/wb-setup-project.ts";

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
// first step not done of `steps`. `groups` are the project groups of the store.
async function openOn(t, steps, routes = {}, groups = []) {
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
  data.$store = {
    connection: { identityMark: () => "🤖", loadIdentity: () => Promise.resolve() },
    projects: projectsStore(groups),
  };
  await data.init();
  return { data, sent };
}

// The members of the projects store that step 3 reads.
function projectsStore(groups, openSlug = null) {
  return {
    openSlug,
    fleetGroups: () => groups,
    repoRef: (p) => p.key ?? p.slug,
    osOf: (g) => g.os,
    groupHostPrefix: () => "",
  };
}

const row = (slug, path, extra = {}) => ({ slug, name: slug, path, branch: "main", ...extra });
const WSL = { local: false, environment: "WSL: Ubuntu", os: "linux" };
const HERE = { local: true, environment: "Windows 11", os: "windows" };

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
  await data.continueStep();
  assert.equal(data.step, 4);
  assert.deepEqual(stepPosts(sent), ["step=security&outcome=skipped", "step=project&outcome=done"]);
});

test("No login is picked by default, and the code login shows its steps", async (t) => {
  const { data } = await openOn(t, { name: "done" });
  assert.equal(data.security.login, "none");
  assert.equal(data.noLoginShown(), true);
  assert.equal(data.codeChosen(), false);
  assert.equal(data.choiceClass("none"), "picked");
  data.security.login = "code";
  assert.equal(data.codeChosen(), true);
  assert.equal(data.choiceClass("code"), "picked");
  assert.equal(data.choiceClass("none"), "");
});

test("No login records the security step as skipped and changes no login", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.security.login = "code";
  await data.continueStep();
  assert.equal(data.error, "Show the QR code and scan it with the app.");
  assert.deepEqual(stepPosts(sent), []);
  data.security.login = "none";
  await data.continueStep();
  assert.deepEqual(stepPosts(sent), ["step=security&outcome=skipped"]);
  assert.equal(data.step, 3);
  assert.ok(!sent.some((s) => s.key.includes("/api/security/")), "a skip changed the login");
});

test("the password is set before the authenticator", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.security.login = "code";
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

test("the 6th digit confirms the code at once, and Continue does not confirm it again", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.security.login = "code";
  await data.showQr();
  const confirms = () => sent.filter((s) => s.key === "POST /api/security/totp/confirm").length;
  data.security.code = "12345";
  await data.codeTyped();
  assert.equal(confirms(), 0, "five digits are not checked");
  data.security.code = "123456";
  await data.codeTyped();
  assert.equal(confirms(), 1);
  assert.equal(data.totpSet(), true, "the step says the app is added");
  assert.equal(data.step, 2, "the step stays open for the password");
  await data.continueStep();
  assert.equal(confirms(), 1);
  assert.equal(data.step, 3);
});

test("a wrong authenticator code keeps the step open and the password is not set twice", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" }, {
    "POST /api/security/totp/confirm": { confirmed: false },
  });
  data.security.login = "code";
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
  data.security.login = "code";
  await data.showQr();
  data.security.code = "123456";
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

test("a password of only spaces sets no password, as an empty one", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" });
  data.security.login = "code";
  await data.showQr();
  data.security.code = "123456";
  data.security.password = "   ";
  data.security.confirm = "";
  await data.continueStep();
  assert.equal(data.error, "");
  assert.ok(!sent.some((s) => s.key === "POST /api/security/password"));
  assert.deepEqual(stepPosts(sent), ["step=security&outcome=done"]);
});

test("a password the daemon did not set is not recorded as done", async (t) => {
  const { data, sent } = await openOn(t, { name: "done" }, {
    "POST /api/security/password": { password_set: false },
  });
  data.security.login = "code";
  await data.showQr();
  data.security.code = "123456";
  data.security.password = "correct horse";
  data.security.confirm = "correct horse";
  await data.continueStep();
  assert.notEqual(data.error, "");
  assert.equal(data.security.passwordSet, false);
  assert.deepEqual(stepPosts(sent), []);
});

test("the code login needs the app, and a password alone is not enough", async (t) => {
  const pw = await openOn(t, { name: "done" });
  pw.data.security.login = "code";
  pw.data.security.password = "correct horse";
  pw.data.security.confirm = "correct horse";
  await pw.data.continueStep();
  assert.equal(pw.data.error, "Show the QR code and scan it with the app.");
  assert.ok(!pw.sent.some((s) => s.key === "POST /api/security/password"));
  assert.deepEqual(stepPosts(pw.sent), []);

  const totp = await openOn(t, { name: "done" });
  totp.data.security.login = "code";
  await totp.data.showQr();
  totp.data.security.code = "123456";
  await totp.data.continueStep();
  assert.deepEqual(stepPosts(totp.sent), ["step=security&outcome=done"]);
  assert.ok(!totp.sent.some((s) => s.key === "POST /api/security/password"));
});

test("Back shows the project step again and does not pass it", async (t) => {
  const steps = { name: "done", security: "done", project: "done" };
  const { data, sent } = await openOn(t, steps, { "GET /api/repos": [200, [PROJECT]] });
  assert.equal(data.step, 4);
  await data.back();
  assert.equal(data.step, 3);
  assert.deepEqual(stepPosts(sent), []);
});

test("a project added on a peer lets the project step go on", async (t) => {
  const peer = { ...WSL, rows: [row("kiln", "/home/me/kiln", { key: "wsl/kiln" })] };
  const { data, sent } = await openOn(t, { name: "done", security: "done" }, {}, [peer]);
  await data.continueStep();
  assert.equal(data.step, 4);
  assert.deepEqual(stepPosts(sent), ["step=project&outcome=done"]);
});

test("the project added names its place and system, the open one first", () => {
  const here = { ...HERE, rows: [row("kiln", "kiln", { root: "C:\\Dev\\kiln" })] };
  const peer = { ...WSL, rows: [row("ash", "/home/me/ash", { key: "wsl/ash" })] };
  const [first] = addedProjects(projectsStore([here, peer]));
  assert.equal(first.place, "This computer · Windows 11");
  assert.equal(first.icon, "bi-windows");
  assert.equal(first.path, "C:\\Dev\\kiln");
  const [open] = addedProjects(projectsStore([here, peer], "wsl/ash"));
  assert.deepEqual([open.name, open.place, open.icon], ["ash", "WSL: Ubuntu", "bi-terminal"]);
  assert.deepEqual(addedProjects(projectsStore([])), []);
});
