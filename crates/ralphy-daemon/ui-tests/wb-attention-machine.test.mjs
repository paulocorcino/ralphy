// Unit tests for the two machine kinds of the attention list (assets/ui/wb-attention-kinds.ts):
// the rows of short memory and a nearly full disk, over the golden fixtures of `GET /api/attention`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, partMarkup } from "./harness.mjs";
import { wbAttention } from "../assets/ui/wb-attention.ts";
import { machineStore } from "../assets/ui/wb-machine-store.ts";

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
  const data = wbAttention();
  assert.equal(data.kindOf(memory()), "Short of memory");
  assert.equal(data.kindOf(disk()), "A disk is nearly full");
  assert.equal(data.subOf(memory()), "Short of memory · commit");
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

test("a machine request row has no Dismiss", () => {
  const data = wbAttention();
  assert.equal(data.canDismiss(memory()), false);
  assert.equal(data.canDismiss(disk()), false);
  assert.match(partMarkup("wb-attention.part.html"), /x-show="canDismiss\(r\)"/u);
});

test("machine-open opens the load summary of that machine", () => {
  const local = { key: "local", daemon: "", local: true, header: true, rows: [] };
  const peer = { key: "01AAAAAAAAAAAAAAAAAAAAAAAA", daemon: "01AAAAAAAAAAAAAAAAAAAAAAAA", local: false, header: true, rows: [] };
  globalThis.window = new EventTarget();
  try {
    const store = machineStore({});
    store.init();
    assert.deepEqual([store.summaryOpen(local), store.summaryOpen(peer)], [false, false]);
    window.dispatchEvent(new CustomEvent("workbench:machine-open", { detail: { daemon: "01AAAAAAAAAAAAAAAAAAAAAAAA" } }));
    assert.deepEqual([store.summaryOpen(local), store.summaryOpen(peer)], [false, true]);
    window.dispatchEvent(new CustomEvent("workbench:machine-open", { detail: { daemon: null } }));
    assert.deepEqual([store.summaryOpen(local), store.summaryOpen(peer)], [true, true]);
  } finally {
    delete globalThis.window;
  }
});
