// Unit tests for the two machine kinds of the attention list (assets/ui/wb-attention-kinds.ts):
// the rows of short memory and a nearly full disk, over the golden fixtures of `GET /api/attention`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fixture, partMarkup, UI } from "./harness.mjs";
import { wbAttention } from "../assets/ui/wb-attention.ts";

// The component with the stores of a page that has no other computer.
function attention() {
  const data = wbAttention();
  const projects = { liveSessions: [], projects: [], fleetPeers: [], fleetThis: null };
  data.$store = { projects };
  return data;
}

const memory = () => fixture("api-attention--memory-short").requests[0];
const disk = () => fixture("api-attention--disk-nearly-full").requests[0];

// The events `act` sends on a fake window.
function actOn(request) {
  const sent = [];
  globalThis.window = { dispatchEvent: (e) => sent.push([e.type, e.detail]) };
  try {
    wbAttention().act(request);
  } finally {
    delete globalThis.window;
  }
  return sent;
}

test("machine rows name short memory and a full disk", () => {
  const data = attention();
  assert.equal(data.kindOf(memory()), "Short of memory");
  assert.equal(data.kindOf(disk()), "A disk is nearly full");
  assert.equal(data.subOf(memory()), "Short of memory · reserved memory");
  assert.equal(data.subOf(disk()), "A disk is nearly full · C: has 4.0 GB free (4 %)");
  for (const request of [memory(), disk()]) {
    assert.equal(data.actionOf(request), "machine", request.kind);
    assert.equal(data.dotOf(request), "", request.kind);
    assert.equal(data.actionTitle(request), "Show the load of this machine", request.kind);
  }
});

test("a peer machine row opens that machine", () => {
  const peer = { ...memory(), id: "01AAAAAAAAAAAAAAAAAAAAAAAA/machine-memory" };
  assert.deepEqual(actOn(peer), [["workbench:machine-open", { daemon: "01AAAAAAAAAAAAAAAAAAAAAAAA" }]]);
});

test("a local machine request opens this machine", () => {
  assert.deepEqual(actOn(disk()), [["workbench:machine-open", { daemon: null }]]);
  assert.deepEqual(actOn({ ...disk(), id: "machine-disk:%2F" }), [
    ["workbench:machine-open", { daemon: null }],
  ]);
});

const closed = () => fixture("api-attention--secret-closed").requests[0];

test("a secret that does not open names the computer and shows its text on a click", () => {
  const data = attention();
  const request = closed();
  assert.equal(data.kindOf(request), "A secret does not open");
  assert.equal(data.nameOf(request), "This computer");
  assert.match(data.subOf(request), /^A secret does not open · The daemon token does not open: /u);
  assert.equal(data.dotOf(request), "");
  assert.equal(data.isWhole(request), false);
  data.act(request);
  assert.equal(data.isWhole(request), true);
  data.act(request);
  assert.equal(data.isWhole(request), false);
  // pin: node lays out no text, and runs no binding of the markup.
  assert.match(partMarkup("wb-attention.part.html"), /:class="\{ whole: isWhole\(r\) \}"/u);
  const css = readFileSync(join(UI, "styles", "02-rail-sidebar.css"), "utf8");
  const cut = css.indexOf("\n.attention-sub {");
  const whole = css.indexOf("\n.attention-main.whole .attention-sub {");
  assert.ok(cut !== -1 && whole > cut, "the rule for the whole text comes after");
});

test("a row says which computer it is about when there are two", () => {
  const data = attention();
  const id = "01AAAAAAAAAAAAAAAAAAAAAAAA";
  data.$store.projects.fleetPeers = [{ daemon_id: id, name: "wsl", environment: "WSL: Ubuntu" }];
  const secret = { ...closed(), id: `${id}/secret:daemon-token` };
  assert.equal(data.nameOf(secret), "WSL: Ubuntu");
  assert.match(data.subOf(secret), /^A secret does not open · The daemon/u, "it is not said twice");
  const vault = { ...secret, kind: "vault-full", repo: `${id}/owner/r`, detail: "a.txt" };
  assert.equal(data.nameOf(vault), "owner/r");
  assert.equal(data.subOf(vault), "The vault is full · WSL: Ubuntu · a.txt");
});
