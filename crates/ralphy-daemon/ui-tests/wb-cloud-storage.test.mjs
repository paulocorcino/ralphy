// Unit tests for assets/ui/wb-cloud-storage.ts — Settings → Cloud storage, the connection of this
// daemon and its peers to Google Drive. Runs the real source with no DOM, over the daemon's own
// replies (`fixtures/api-cloud-storage*.json`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { POLL_MS, cloudStorage } from "../assets/ui/wb-cloud-storage.ts";
import { bindingNames, fixture, partMarkup, swapFetch } from "./harness.mjs";

const WAITING = fixture("api-cloud-storage-connect");
const local = (connection, provider = "google-drive") => ({ local: { provider, connection }, peers: [] });

// The section with a daemon that answers each request with the next reply, and keeps what it was
// sent. The component is destroyed after the test, so no read waits on a timer.
function withDaemon(t, replies) {
  const sent = [];
  swapFetch(t, (url, init = {}) => {
    sent.push({ url: String(url), method: init.method, body: init.body });
    const [status, body] = replies.shift();
    return Promise.resolve({ ok: status < 300, status, json: () => Promise.resolve(body) });
  });
  const s = cloudStorage();
  s.$store = { modals: { askConfirm: () => Promise.resolve(true) } };
  t.after(() => s.destroy());
  return { s, sent };
}

test("cloud storage shows the code and a qr code while it waits", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  globalThis.qrcode = () => ({
    addData(uri) { this.uri = uri; },
    make() {},
    createImgTag() { return `<img alt="${this.uri}">`; },
  });
  t.after(() => delete globalThis.qrcode);
  const { s, sent } = withDaemon(t, [[200, local({ state: "disconnected" })], [200, WAITING], [200, local(WAITING)]]);
  await s.load();
  assert.equal(s.isWaiting(), false);
  await s.connect();
  assert.equal(sent[1].url, "/api/cloud-storage/connect");
  assert.equal(sent[1].method, "POST");
  assert.equal(s.isWaiting(), true);
  assert.equal(s.code(), "ABCD-EFGH");
  assert.equal(s.qrHtml(), '<img alt="https://example.test/device">');
  t.mock.timers.tick(POLL_MS);
  assert.equal(sent.length, 3, "the section reads the state again while the code waits");
  assert.equal(sent[2].url, "/api/cloud-storage");
});

test("the copy button copies the code and opens the google page", async (t) => {
  const calls = [];
  const real = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", {
    configurable: true,
    value: { clipboard: { writeText: (text) => { calls.push(["copy", text]); return Promise.resolve(); } } },
  });
  globalThis.window = { open: (...args) => calls.push(["open", ...args]) };
  t.after(() => {
    Object.defineProperty(globalThis, "navigator", real);
    delete globalThis.window;
  });
  const { s } = withDaemon(t, [[200, local(WAITING)]]);
  await s.load();
  await s.copyAndOpen();
  assert.deepEqual(calls, [
    ["copy", "ABCD-EFGH"],
    ["open", "https://example.test/device", "_blank", "noopener"],
  ]);
  assert.equal(s.note, "The code is copied.");
});

test("cloud storage shows the connected account", async (t) => {
  const { s, sent } = withDaemon(t, [[200, fixture("api-cloud-storage")], [200, fixture("api-cloud-storage-disconnect")]]);
  await s.load();
  assert.equal(s.isConnected(), true);
  assert.equal(s.canConnect(), false);
  assert.equal(s.stateLine(), "Connected as operator@example.test.");
  await s.disconnect();
  assert.equal(sent[1].url, "/api/cloud-storage/disconnect");
  assert.equal(s.isConnected(), false);
  assert.equal(s.canConnect(), true);
});

test("an expired code offers a new code", async (t) => {
  const { s, sent } = withDaemon(t, [[200, local({ state: "code-expired" })], [200, WAITING]]);
  await s.load();
  assert.equal(s.canConnect(), true);
  assert.equal(s.connectLabel(), "Get a new code");
  await s.connect();
  assert.equal(sent[1].url, "/api/cloud-storage/connect");
  assert.equal(s.code(), "ABCD-EFGH");
});

test("a peer card connects that peer", async (t) => {
  const reply = {
    ...fixture("api-cloud-storage"),
    peers: [
      { daemon_id: "wsl-1", name: "Ubuntu", connection: { state: "disconnected" } },
      { daemon_id: "mac-2", name: "Mac", connection: null },
    ],
  };
  const { s, sent } = withDaemon(t, [[200, reply], [200, WAITING]]);
  await s.load();
  const [ubuntu, mac] = s.peers();
  assert.equal(s.peerCanConnect(ubuntu), true);
  assert.equal(s.peerCanConnect(mac), false, "a peer that did not answer cannot be connected");
  await s.connectPeer(ubuntu);
  assert.deepEqual(sent[1], {
    url: "/api/cloud-storage/connect",
    method: "POST",
    body: JSON.stringify({ daemon_id: "wsl-1" }),
  });
  assert.equal(s.peerCode(s.peers()[0]), "ABCD-EFGH");
  assert.equal(s.isConnected(), true, "this daemon keeps its own connection");
});

test("a build without google drive says it cannot connect", async (t) => {
  const { s } = withDaemon(t, [[200, local({ state: "disconnected" }, null)]]);
  await s.load();
  assert.equal(s.noProvider(), true);
  assert.equal(s.canConnect(), false);
});

test("the vault space switch turns sending on", async (t) => {
  const { s, sent } = withDaemon(t, [[200, fixture("api-cloud-storage")], [200, fixture("api-cloud-storage-space")]]);
  await s.load();
  assert.equal(s.spaceShown(), true);
  assert.equal(s.vaultSpace(), false);
  await s.toggleSpace();
  assert.deepEqual(sent[1], {
    url: "/api/cloud-storage/space",
    method: "POST",
    body: JSON.stringify({ vaults: true }),
  });
  assert.equal(s.vaultSpace(), true);
  assert.match(s.spaceNote(), /encrypted vault file and the folder name/u);
});

// pin: the markup reads only names its component can see —
// node runs no Alpine over the markup, so only its text shows the names.
test("every name the Cloud storage section's markup reads is its own", () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const section = part.slice(part.indexOf('x-data="wbCloudStorage"'), part.indexOf("<template x-if=\"sectionShown(sec.id, 'telegram')"));
  const scope = { ...cloudStorage(), p: {} };
  let read = 0;
  for (const [, attr, value] of section.matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)) {
    if (attr === "x-data" || attr === "x-if" || attr === ":key" || attr === "x-for") continue;
    for (const name of bindingNames(value)) {
      assert.ok(name in scope, `${attr}="${value}" reads ${name}`);
      read++;
    }
  }
  assert.ok(read >= 20, `the markup was read: ${read} names`);
});
