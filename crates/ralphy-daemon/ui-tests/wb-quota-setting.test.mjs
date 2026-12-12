// Unit tests for the plan quota switch of Settings → Daemon (wb-quota-setting.ts) and for the
// Consoles menu of a daemon whose plan quota is off (wb-quota.ts), over the shared replies
// `api-quota` and `quota.enable`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bindingNames, fixture, loadComponent, partMarkup, swapFetch } from "./harness.mjs";

const ROSTER = [
  { id: "claude", label: "claude", accelerator: "1", quota: false },
  { id: "codex", label: "codex", accelerator: "2", quota: true },
];

const section = () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const from = part.indexOf('x-data="wbQuotaSetting"');
  return part.slice(from, part.indexOf("</template>", from));
};

// The switch with a daemon that answers each request with the next reply, and keeps what it
// was sent.
async function withDaemon(t, replies, run) {
  const sent = [];
  swapFetch(t, (url, init = {}) => {
    // The harness's own shell reads the desk; only the quota routes count.
    if (!/^\/api\/(quota|command)/u.test(String(url))) return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
    sent.push({ url: String(url), method: init.method, body: init.body });
    const [status, body] = replies.shift();
    return Promise.resolve({ ok: status < 300, status, json: () => Promise.resolve(body) });
  });
  const { scope } = loadComponent("wbQuotaSetting");
  await run(scope, sent);
}

test("the plan quota switch sends quota.enable with the new value", async (t) => {
  const asked = [[200, fixture("api-quota")], [200, fixture("quota.enable")]];
  await withDaemon(t, asked, async (s, sent) => {
    await s.load();
    assert.deepEqual(sent[0], { url: "/api/quota?local=1", method: "GET", body: undefined });
    assert.equal(s.loaded, true);
    assert.equal(s.enabled, true, "the daemon's reading is on");

    await s.turn(false);
    assert.equal(sent[1].url, "/api/command");
    assert.equal(sent[1].method, "POST");
    const command = JSON.parse(sent[1].body);
    assert.equal(command.verb, "quota.enable");
    assert.deepEqual(command.payload, { enabled: false });
    assert.equal(s.enabled, false, "the switch shows what the daemon answered");
    assert.equal(s.note, "");
  });
});

test("a refused switch keeps its place and says so", async (t) => {
  const refused = { status: "error", message: "Ralphy could not save the plan quota setting" };
  await withDaemon(t, [[200, fixture("api-quota")], [200, refused]], async (s) => {
    await s.load();
    await s.turn(false);
    assert.equal(s.enabled, true, "nothing changed");
    assert.match(s.note, /could not save the plan quota setting/u);
  });
});

// pin: the markup reads only names its component can see.
test("every name the plan quota switch's markup reads is its own", () => {
  const { scope } = loadComponent("wbQuotaSetting");
  let read = 0;
  for (const [, attr, value] of section().matchAll(/\s(x-[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)) {
    if (attr === "x-data") continue;
    for (const name of bindingNames(value)) {
      if (name.startsWith("$")) continue;
      assert.ok(name in scope, `${attr}="${value}" reads ${name}`);
      read++;
    }
  }
  assert.ok(read >= 3, `the markup was read: ${read} names`);
});

test("a daemon with the reading off shows no ring on any row, and every row keeps its slot", () => {
  const { scope, shell } = loadComponent("wbConsoleMenu", { magics: { $nextTick: () => {} } });
  shell.$store.projects.roster = ROSTER;
  shell.$store.projects.setOpen("o/r");
  const on = fixture("api-quota");
  scope.showQuota("o/r", on);
  assert.equal(scope.consoleItems().find((it) => it.kind === "codex").quota.has, true);

  scope.showQuota("o/r", { ...on, enabled: false });
  for (const row of scope.consoleItems()) {
    assert.equal(row.quota.has, false, `${row.kind} shows no ring`);
    assert.equal(row.quota.slot, true, `${row.kind} keeps its slot`);
    assert.equal(row.quota.text, "");
    assert.deepEqual(row.quota.details, []);
  }
});
