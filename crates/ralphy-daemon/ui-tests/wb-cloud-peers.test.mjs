// Unit tests for the Peers part of Settings → Cloud storage (assets/ui/wb-cloud-peers.ts, called by
// wb-cloud-storage.ts): the row of each peer state and the switch of a peer, over the daemon's own
// reply (`fixtures/api-cloud-storage.json`, one peer per state).
import { test } from "node:test";
import assert from "node:assert/strict";
import { cloudStorage } from "../assets/ui/wb-cloud-storage.ts";
import { fixture, inTimeZone, partMarkup, swapFetch } from "./harness.mjs";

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

// The markup of the peer list, from its heading to its first row.
const peerList = () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const start = part.indexOf('class="cloud-peers"');
  return part.slice(start, part.indexOf('x-for="p in peers()"', start));
};

// The markup of one peer row.
const peerRow = () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const start = part.indexOf('x-for="p in peers()"');
  assert.ok(start > 0, "the section lists the peers");
  return part.slice(start, part.indexOf("</template>", start));
};

test("the peers section shows each peer state", async (t) => {
  inTimeZone(t, "America/Sao_Paulo");
  const { s } = withDaemon(t, [[200, fixture("api-cloud-storage")]]);
  await s.load();
  assert.equal(s.hasPeers(), true);
  const rows = s.peers().map((p) => [p.name, s.peerLine(p), s.peerBadgeText(p), s.peerSwitchShown(p)]);
  assert.deepEqual(rows, [
    ["Desktop", "Last cloud copy sent at 14 Dec 2026, 06:00.", "", true],
    ["Laptop", "This peer sends its vaults with its own Google Drive.", "Own Google Drive", false],
    ["Server", "Laptop sends the vaults of this peer.", "Sent by another daemon", false],
    ["Tablet", "This peer did not answer. Its state shows here when it answers.", "No answer", false],
    ["Ubuntu", "Update Ralphy on this peer. Then it can send its vaults through this daemon.", "Update needed", false],
  ]);
  const served = s.peers()[0];
  const failed = { ...served.cloud.vaults[0], state: "failed", error: "the network is down" };
  const pending = { ...served.cloud.vaults[0], state: "pending" };
  const withVault = (v, on = true) => ({ ...served, cloud: { ...served.cloud, vault_space: on, vaults: [v] } });
  assert.equal(s.peerLine(withVault(failed)), "Could not send the vault of “project”: the network is down.");
  assert.equal(s.peerBadgeClass(withVault(failed)), "badge tone-danger");
  assert.equal(s.peerLineClass(withVault(failed)), "error-line");
  assert.equal(s.peerLineClass(served), "help-text");
  assert.equal(s.peerLine(withVault(pending)), "A change waits to be sent.");
  assert.equal(s.peerLine(withVault(pending, false)), "Turn on the switch to send the vaults of this peer.");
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

test("the peer list waits for this daemon to connect", async (t) => {
  const reply = fixture("api-cloud-storage");
  reply.local.connection = { state: "disconnected" };
  const { s } = withDaemon(t, [[200, reply]]);
  await s.load();
  assert.equal(s.hasPeers(), true);
  assert.match(s.peersNote(), /^Connect Google Drive first\./u);
  assert.match(peerList(), /x-show="isConnected\(\)"/u, "the rows hide while this daemon is not connected");
});
