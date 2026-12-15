// Unit tests for assets/ui/wb-cloud-restore.ts — the Restore list of Settings → Cloud storage:
// the cloud copies, a version, the target checkout and Install. Runs the real source with no DOM,
// over the daemon's own replies (`fixtures/api-cloud-storage-*.json`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { cloudRestore } from "../assets/ui/wb-cloud-restore.ts";
import { wbVaultDialog } from "../assets/ui/wb-vault-dialog.ts";
import { bindingNames, fixture, inTimeZone, partMarkup, swapFetch } from "./harness.mjs";

const COPY = "0b0e8f5e-6c3b-4f6a-9d7e-1a2b3c4d5e6f";

const version = (name, created, head = false) => ({ version: name, host: "host-a", created, size: 100, head });
const COPIES = {
  copies: [
    {
      copy: COPY,
      label: { folder: "source", remote: "git@example.test:o/source.git" },
      origin_host: "Host-A",
      created: "2026-12-01T10:00:00Z",
      versions: [
        version("20261213T100000Z-host-a-0000abcd.vault", "2026-12-13T10:00:00Z", true),
        version("20261201T100000Z-host-a-00001234.vault", "2026-12-01T10:00:00Z"),
      ],
    },
    {
      copy: "11111111-2222-4333-8444-555555555555",
      label: { folder: "other", remote: null },
      origin_host: "Host-B",
      created: "2026-11-02T08:30:00Z",
      versions: [version("20261102T083000Z-host-b-0000ffff.vault", "2026-11-02T08:30:00Z", true)],
    },
  ],
};

const PEER = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const target = (repo, daemonId = null, host = "Main-Host") => ({ daemon_id: daemonId, host, repo, label: repo });
const TARGETS = { targets: [target("alpha"), target("beta"), target("gamma", PEER, "Ubuntu-Host")] };

// The list with a daemon: `fetch` answers the copies and the targets (`targets`), and each post
// with the next of `installs`; each `vault.state` answers the vault id that `ids` gives its repo.
// `confirm` is the operator's answer. `sent` keeps the posts.
function withDaemon(t, opts = {}) {
  const { ids = {}, installs = [[200, fixture("api-cloud-storage-install")]], confirm = true } = opts;
  const sent = [];
  const reads = [];
  const asked = [];
  const answers = { "/api/cloud-storage/copies": COPIES, "/api/cloud-storage/targets": opts.targets ?? TARGETS };
  swapFetch(t, (url, init = {}) => {
    const call = { url: String(url), method: init.method, body: init.body };
    (init.method === "POST" ? sent : reads).push(call);
    const [status, body] = init.method === "POST" ? installs.shift() : [200, answers[call.url]];
    return Promise.resolve({ ok: status < 300, status, json: () => Promise.resolve(body) });
  });
  globalThis.window = {
    WBDaemon: {
      observe: (verb, payload) => {
        assert.equal(verb, "vault.state");
        const id = ids[payload.repo] ?? null;
        return Promise.resolve({ status: "ok", state: "none", cloud: { available: true, vault_id: id } });
      },
    },
    dispatchEvent: () => true,
  };
  t.after(() => delete globalThis.window);
  const s = cloudRestore();
  s.$store = { modals: { askConfirm: (o) => { asked.push(o); return Promise.resolve(confirm); } } };
  return { s, sent, reads, asked };
}

test("the restore list shows each cloud copy with its versions, in the browser's time zone", async (t) => {
  inTimeZone(t, "America/Sao_Paulo");
  const { s, reads } = withDaemon(t);
  await s.openList({ repo: null });
  assert.deepEqual(reads.map((r) => r.url), ["/api/cloud-storage/copies", "/api/cloud-storage/targets"]);
  assert.equal(s.open, true);
  const [first, second] = s.copies;
  assert.equal(s.copyName(first), "source");
  assert.equal(s.copyFrom(first), "From Host-A, newest 13 Dec 2026, 07:00");
  assert.equal(s.copyFrom(second), "From Host-B, newest 2 Nov 2026, 05:30");
  s.choose(first);
  assert.equal(s.isChosen(first), true);
  assert.deepEqual(
    s.versions().map((v) => s.versionText(v)),
    ["13 Dec 2026, 07:00 · host-a · newest", "1 Dec 2026, 07:00 · host-a"],
  );
});

test("the checkout with the same vault id is chosen first", async (t) => {
  const { s } = withDaemon(t, { ids: { beta: COPY, alpha: "99999999-0000-4000-8000-000000000000" } });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  assert.deepEqual(s.targets().map((p) => s.targetKey(p)), ["beta", "alpha", `${PEER}/gamma`], "the same vault first");
  assert.equal(s.target, "beta");
  s.choose(s.copies[1]);
  assert.equal(s.target, "alpha", "no project holds that vault: the first one is chosen");
});

test("an empty vault offers restore from cloud", async (t) => {
  const events = [];
  globalThis.window = { dispatchEvent: (e) => { events.push(e); return true; } };
  t.after(() => delete globalThis.window);
  const dialog = wbVaultDialog();
  dialog.vaultOpen = true;
  dialog.$store = { vault: { state: "none", repo: "alpha", checkout: "", cloud: { available: true }, closeView() {} } };
  assert.equal(dialog.canRestoreFromCloud(), true);
  const part = partMarkup("wb-vault-dialog.part.html");
  const create = part.slice(part.indexOf('class="sec-card vault-create"'), part.indexOf('class="sec-card vault-open"'));
  assert.match(create, /@click="restoreFromCloud\(\)"/u, "the empty state has the button");
  assert.match(create, /x-show="canRestoreFromCloud\(\)"/u);
  dialog.restoreFromCloud();
  assert.equal(dialog.vaultOpen, false, "the vault modal gives way to the list");
  const sent = events.find((e) => e.type === "workbench:cloud-restore-open");
  assert.deepEqual(sent.detail, { repo: "alpha" });

  const { s } = withDaemon(t);
  await s.openList(sent.detail);
  s.choose(s.copies[1]);
  assert.equal(s.target, "alpha");
  assert.deepEqual(s.targets().map((p) => s.targetKey(p)), ["alpha"], "the target is fixed");
  dialog.$store.vault.state = "closed";
  assert.equal(dialog.canRestoreFromCloud(), false, "a vault that exists is not empty");
});

test("install asks first and names the target", async (t) => {
  const { s, sent, asked } = withDaemon(t, { confirm: false });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.pickTarget("beta");
  await s.install();
  assert.equal(asked.length, 1);
  assert.match(asked[0].message, /vault of beta\./u, "the confirmation names the target");
  assert.match(asked[0].message, /current vault .*kept as a backup/u);
  assert.equal(sent.length, 0, "a cancelled confirmation posts nothing");
});

test("an older version can be installed", async (t) => {
  const { s, sent } = withDaemon(t, {
    installs: [[200, { installed: "C:/work/alpha/.ralphy.vault", backup: null }]],
  });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.pickVersion("20261201T100000Z-host-a-00001234.vault");
  await s.install();
  assert.deepEqual(sent[0], {
    url: "/api/cloud-storage/install",
    method: "POST",
    body: JSON.stringify({ copy: COPY, version: "20261201T100000Z-host-a-00001234.vault", repo: "alpha" }),
  });
  assert.equal(s.note, "Installed in alpha. Open the vault with the password of the copy.");
});

test("a refused install says why", async (t) => {
  const { s } = withDaemon(t, { installs: [[422, null]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  await s.install();
  assert.equal(s.note, "That version is not a vault file. Nothing was written.");
});

test("an install refused because a vault appeared says so", async (t) => {
  const { s } = withDaemon(t, { installs: [[412, null]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  await s.install();
  assert.equal(s.note, "A vault appeared in that folder. Nothing was written. Read the list again.");
});

test("open without installing shows the entries read only", async (t) => {
  const { s, sent } = withDaemon(t, { installs: [[200, fixture("api-cloud-storage-open")]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  assert.equal(s.openBlocked(), true, "the password is asked first");
  s.password = "secret";
  await s.openCopy();
  assert.deepEqual(sent[0], {
    url: "/api/cloud-storage/open",
    method: "POST",
    body: JSON.stringify({ copy: COPY, version: s.version, password: "secret" }),
  });
  assert.equal(s.password, "", "the page does not keep the password");
  assert.deepEqual(s.opened.map((e) => e.path), [".env"]);
  assert.equal(s.isOpened(), true);
  const part = partMarkup("wb-cloud-restore.part.html");
  const list = part.slice(part.indexOf('class="cloud-opened'), part.indexOf('class="sec-note"'));
  assert.match(list, /@click="restoreEntry\(entry\)"/u);
  assert.doesNotMatch(list, /edit|delete|rename/iu, "the list has no edit action");
});

test("a wrong password says so and shows no entries", async (t) => {
  const { s } = withDaemon(t, { installs: [[401, null]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.password = "nope";
  await s.openCopy();
  assert.deepEqual(s.opened, []);
  assert.equal(s.note, "That is not the password of this copy.");
});

test("a secret on a link in clear text is refused with its own text", async (t) => {
  const { s } = withDaemon(t, { installs: [[426, null], [200, fixture("api-cloud-storage-open")], [426, null]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.password = "secret";
  await s.openCopy();
  const notSafe = "This link is not safe for a secret. Use Ralphy on this computer or over https.";
  assert.equal(s.note, `${notSafe} The copy was not opened.`);
  s.password = "secret";
  await s.openCopy();
  await s.restoreEntry(s.opened[0]);
  assert.equal(s.note, `${notSafe} Nothing was written.`);
});

test("an entry of an opened copy is restored to the chosen checkout", async (t) => {
  const { s, sent } = withDaemon(t, {
    installs: [[200, fixture("api-cloud-storage-open")], [200, fixture("api-cloud-storage-restore-entry")]],
  });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.pickTarget("beta");
  s.password = "secret";
  await s.openCopy();
  await s.restoreEntry(s.opened[0]);
  assert.deepEqual(sent[1], {
    url: "/api/cloud-storage/restore-entry",
    method: "POST",
    body: JSON.stringify({ copy: COPY, version: s.version, entry: ".env", repo: "beta" }),
  });
  assert.equal(s.note, "Restored .env into beta.");
});

test("a restored entry that exists asks before it replaces the file", async (t) => {
  const ask = { restored: false, ask: "overwrite", target: ".env" };
  const { s, sent, asked } = withDaemon(t, {
    installs: [[200, fixture("api-cloud-storage-open")], [200, ask], [200, fixture("api-cloud-storage-restore-entry")]],
  });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.password = "secret";
  await s.openCopy();
  await s.restoreEntry(s.opened[0]);
  assert.equal(asked.length, 1);
  assert.equal(asked[0].danger, true);
  assert.equal(JSON.parse(sent[2].body).overwrite, true);
});

test("delete this copy asks first", async (t) => {
  const { s, sent, asked } = withDaemon(t, { confirm: false, installs: [[200, fixture("api-cloud-storage-delete")]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  await s.deleteCopy();
  assert.equal(asked.length, 1);
  assert.match(asked[0].message, /source/u, "the confirmation names the copy");
  assert.match(asked[0].message, /2 versions/u, "and its number of versions");
  assert.equal(asked[0].danger, true);
  assert.equal(sent.length, 0, "a cancelled confirmation posts nothing");
  asked.length = 0;
  s.$store.modals.askConfirm = (opts) => { asked.push(opts); return Promise.resolve(true); };
  await s.deleteCopy();
  assert.deepEqual(sent[0], { url: "/api/cloud-storage/delete", method: "POST", body: JSON.stringify({ copy: COPY }) });
  assert.deepEqual(s.copies.map((c) => c.copy), ["11111111-2222-4333-8444-555555555555"]);
  assert.equal(s.chosen, "");
});

test("the restore targets name the host of each peer checkout", async (t) => {
  const { s } = withDaemon(t, { targets: fixture("api-cloud-storage-targets") });
  await s.openList({ repo: null });
  s.choose(s.copies[1]);
  assert.deepEqual(s.targets().map((x) => s.targetText(x)), [
    "owner/here",
    "owner/project on Peer-Host",
    "widget on Peer-Host",
  ]);
});

test("an install into a peer checkout posts its daemon id", async (t) => {
  const reply = { installed: "/home/me/gamma/.ralphy.vault", backup: null };
  const { s, sent } = withDaemon(t, { installs: [[200, reply], [403, null]] });
  await s.openList({ repo: null });
  s.choose(s.copies[0]);
  s.pickTarget(`${PEER}/gamma`);
  await s.install();
  assert.deepEqual(sent[0], {
    url: "/api/cloud-storage/install",
    method: "POST",
    body: JSON.stringify({ copy: COPY, version: s.version, repo: "gamma", daemon_id: PEER }),
  });
  assert.equal(s.note, "Installed in gamma on Ubuntu-Host. Open the vault with the password of the copy.");
  await s.install();
  assert.match(s.note, /^Open the vault of this project on its peer first/u, "a peer with no grant");
});

// pin: the markup reads only names its component can see.
test("every name the restore list's markup reads is its own", () => {
  const part = partMarkup("wb-cloud-restore.part.html");
  const scope = { ...cloudRestore(), c: {}, v: {}, t: {}, entry: {}, $store: {}, $event: {} };
  let read = 0;
  for (const [, attr, value] of part.matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)) {
    if (attr === "x-data" || attr === ":key" || attr === "x-for") continue;
    for (const name of bindingNames(value)) {
      assert.ok(name in scope, `${attr}="${value}" reads ${name}`);
      read++;
    }
  }
  assert.ok(read >= 15, `the markup was read: ${read} names`);
});
