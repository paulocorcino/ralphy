// Unit tests for the two machine kinds of the attention list (assets/ui/wb-attention-kinds.ts):
// the rows of short memory and a nearly full disk, over the golden fixtures of `GET /api/attention`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fixture, partMarkup, UI } from "./harness.mjs";
import { wbAttention } from "../assets/ui/wb-attention.ts";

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

test("a machine request row has no Dismiss", () => {
  const data = wbAttention();
  assert.equal(data.canDismiss(memory()), false);
  assert.equal(data.canDismiss(disk()), false);
  assert.match(partMarkup("wb-attention.part.html"), /x-show="canDismiss\(r\)"/u);
});

const closed = () => fixture("api-attention--secret-closed").requests[0];

test("a secret that does not open is a row with no action and no Dismiss", () => {
  const data = wbAttention();
  const request = closed();
  assert.equal(request.kind, "secret-closed");
  assert.equal(data.kindOf(request), "A secret does not open");
  assert.match(data.subOf(request), /^A secret does not open · The daemon token does not open: /u);
  assert.equal(data.actionOf(request), "none");
  assert.equal(data.dotOf(request), "");
  assert.equal(data.canDismiss(request), false);
  assert.deepEqual(actOn(request), []);
});

// pin: node lays out no text — the rule that shows the whole text of a row that opens nothing.
test("the text of a request with no action is not cut", () => {
  const markup = partMarkup("wb-attention.part.html");
  assert.match(markup, /class="attention-main"[^>]*:disabled="actionOf\(r\) === 'none'"/u);
  const css = readFileSync(join(UI, "styles", "02-rail-sidebar.css"), "utf8");
  const cut = css.indexOf("\n.attention-sub {");
  const whole = css.indexOf("\n.attention-main:disabled .attention-sub {");
  assert.ok(cut !== -1 && whole > cut, "the rule for the row with no action comes after");
  const body = css.slice(whole, css.indexOf("}", whole));
  assert.match(body, /display: block;/u);
  assert.match(body, /-webkit-line-clamp: none;/u);
});
