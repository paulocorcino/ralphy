// Tests for a peer that did not answer a joined read: the daemon names it in
// `x-ralphy-unanswered`, and the Projects panel and the attention list keep
// its last rows, not an empty list.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadShell, swapFetch } from "./harness.mjs";
import { wbAttention } from "../assets/ui/wb-attention.ts";

const PEER = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
const HEADER = "x-ralphy-unanswered";

// A reply of the daemon: its body, and the peers it names as not answered.
function reply(body, unanswered = "") {
  return {
    ok: true,
    status: 200,
    headers: { get: (name) => (name === HEADER && unanswered !== "" ? unanswered : null) },
    json: () => Promise.resolve(body),
  };
}

const peerConsole = { id: 1, repo: `${PEER}/o/r`, daemon_id: PEER, record: "w-peer" };
const FLEET_PEER = { daemon_id: PEER, name: "wsl", environment: "WSL: Ubuntu", state: "reachable" };

test("a peer named in x-ralphy-unanswered shows as unknown in the projects panel", async (t) => {
  const state = loadShell().state.$store.projects;
  state.fleetPeers = [FLEET_PEER];
  state.setProjects([{ slug: "o/r", key: `${PEER}/o/r`, daemon: PEER, state: "idle", tree: [] }]);
  const answers = [reply([peerConsole]), reply([], PEER), reply([peerConsole])];
  swapFetch(t, () => Promise.resolve(answers.shift()));
  await state.refreshLive();
  assert.equal(state.projects[0].state, "live");
  assert.ok(state.peerReads[PEER] > 0, "the good read is stamped");
  // A known time for the good read: the failed read must not replace it.
  const goodRead = new Date(2020, 0, 2, 9, 5).getTime();
  state.peerReads = { [PEER]: goodRead };
  await state.refreshLive();
  assert.deepEqual(state.liveSessions, [peerConsole], "its consoles are kept, not dropped");
  assert.equal(state.projects[0].state, "live", "its row is not shown as having no consoles");
  assert.deepEqual(state.readNotices(), [], "a silent peer puts no notice over the list");
});

// The attention list as the page builds it, reading `answers` in turn.
function attentionPage(t, answers) {
  const saved = ["window", "document"].map((n) => [n, Object.getOwnPropertyDescriptor(globalThis, n)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  globalThis.window = { addEventListener() {}, setInterval: () => 0, location: { search: "" } };
  globalThis.document = { title: "Ralphy", hidden: false, addEventListener() {} };
  swapFetch(t, () => Promise.resolve(answers.shift()));
  const data = wbAttention();
  data.$store = { projects: { liveSessions: [], projects: [], fleetPeers: [FLEET_PEER] } };
  return data;
}

const request = (id) => ({ id, kind: "console-waiting", vendor: "claude", since: "2026-12-11T10:00:00Z", dismissable: true });

test("the requests of a silent peer stay until they are cleared here", async (t) => {
  const mine = request("a-1");
  const theirs = request(`${PEER}/a-2`);
  const data = attentionPage(t, [
    reply({ requests: [mine, theirs] }),
    reply({ requests: [mine] }, PEER),
    reply({ requests: [mine] }, PEER),
    reply({ requests: [mine, theirs] }),
  ]);
  await data.read();
  await data.read();
  assert.deepEqual(data.requests, [mine, theirs], "the peer's last requests stay");
  // The peer cannot be asked: the page clears its copy, with no POST.
  await data.dismiss(theirs);
  assert.deepEqual(data.requests, [mine]);
  await data.read();
  assert.deepEqual(data.requests, [mine, theirs], "a peer that answers again lists what it has");
});
