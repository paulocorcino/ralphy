// Unit tests for the Peers part of Settings → Cloud storage (assets/ui/wb-cloud-peers.ts, called by
// wb-cloud-storage.ts): the row of each peer state and the switch of a peer, over the daemon's own
// reply (`fixtures/api-cloud-storage.json`, one peer per state).
import { test } from "node:test";
import assert from "node:assert/strict";
import { cloudStorage } from "../assets/ui/wb-cloud-storage.ts";
import { fixture, partMarkup, swapFetch } from "./harness.mjs";

// The section over a daemon that answers each request with the next reply, and keeps what it was
// sent.
function withDaemon(t, replies) {
  const sent = [];
  swapFetch(t, (url, init = {}) => {
    sent.push({ url: String(url), method: init.method, body: init.body });
    const [status, body] = replies.shift();
    return Promise.resolve({ ok: status < 300, status, json: () => Promise.resolve(body) });
  });
  const s = cloudStorage();
  t.after(() => s.destroy());
  return { s, sent };
}

// The markup of one peer row.
const peerRow = () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const start = part.indexOf('x-for="p in peers()"');
  assert.ok(start > 0, "the section lists the peers");
  return part.slice(start, part.indexOf("</template>", start));
};

test("the peers section shows each peer state", async (t) => {
  const { s } = withDaemon(t, [[200, fixture("api-cloud-storage")]]);
  await s.load();
  assert.equal(s.hasPeers(), true);
  const rows = s.peers().map((p) => [p.name, s.peerLine(p), s.peerSwitchShown(p)]);
  assert.deepEqual(rows, [
    ["Desktop", "Sent at 2026-12-14 09:00 UTC", true],
    ["Laptop", "Uses its own Google Drive", false],
    ["Server", "Sent by Laptop", false],
    ["Tablet", "Did not answer", false],
    ["Ubuntu", "Update this peer to send its vaults", false],
  ]);
  const served = s.peers()[0];
  const failed = { ...served.cloud.vaults[0], state: "failed", error: "the network is down" };
  const pending = { ...served.cloud.vaults[0], state: "pending" };
  assert.equal(s.peerLine({ ...served, cloud: { ...served.cloud, vaults: [failed] } }), "Failed: the network is down");
  assert.equal(s.peerLine({ ...served, cloud: { ...served.cloud, vaults: [pending] } }), "Pending");
  assert.doesNotMatch(peerRow(), /Connect|<button/u, "no peer row has a Connect button");
  assert.equal("connectPeer" in s, false);
});

test("the switch of a peer posts its daemon id", async (t) => {
  const reply = fixture("api-cloud-storage");
  reply.peers[0].cloud.vault_space = false;
  const { s, sent } = withDaemon(t, [[200, reply], [200, fixture("api-cloud-storage-space")]]);
  await s.load();
  const desktop = s.peers()[0];
  assert.equal(s.peerSwitchOn(desktop), false);
  await s.togglePeer(desktop);
  assert.deepEqual(sent[1], {
    url: "/api/cloud-storage/space",
    method: "POST",
    body: JSON.stringify({ vaults: true, daemon_id: "01ARZ3NDEKTSV4RRFFQ69G5FB1" }),
  });
  assert.equal(s.peerSwitchOn(desktop), true);
  assert.equal(s.vaultSpace(), false, "this daemon's own switch is not changed");
  assert.match(peerRow(), /@change="togglePeer\(p\)"/u);
});
