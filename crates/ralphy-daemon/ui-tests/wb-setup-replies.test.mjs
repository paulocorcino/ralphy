// The first-run setup replies the daemon's tests pin in `fixtures/api-setup*.json`: the
// fields the setup page reads. A field renamed in the daemon fails its Rust test first,
// then here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

const STEPS = ["agent", "name", "project", "security"];

function assertState(reply, status) {
  assert.equal(reply.status, status);
  assert.deepEqual(Object.keys(reply.steps).toSorted(), STEPS);
  for (const step of STEPS) {
    assert.ok(["open", "done", "skipped"].includes(reply.steps[step]), step);
  }
}

test("api-setup-code: the trade answers the pending setup state", () => {
  const reply = fixture("api-setup-code");
  assertState(reply, "pending");
  assert.equal(reply.steps.name, "open");
});

test("api-setup: the state of a pending setup names each step", () => {
  assertState(fixture("api-setup"), "pending");
});

test("api-setup-identity: a rename answers the new name and avatar", () => {
  const reply = fixture("api-setup-identity");
  assert.equal(reply.name, "kiln");
  assert.equal(typeof reply.avatar, "string");
  assert.ok(reply.avatar.length > 0);
});

test("api-setup-step: a saved step answers the state with that step done", () => {
  const reply = fixture("api-setup-step");
  assertState(reply, "pending");
  assert.equal(reply.steps.name, "done");
});

test("api-setup-status: a page with no setup cookie reads the pending setup", () => {
  const reply = fixture("api-setup-status");
  assert.equal(reply.pending, true);
  assert.equal(reply.next_step, "name");
  assert.equal(reply.this_page_has_setup, false);
});

test("api-setup-open: the open answers a pending setup", () => {
  assertState(fixture("api-setup-open"), "pending");
});

test("api-setup-dismiss: the dismiss answers a done setup", () => {
  assertState(fixture("api-setup-dismiss"), "done");
});

test("setup.dirty: the push carries no fields", () => {
  assert.deepEqual(fixture("setup.dirty"), {});
});

test("api-setup-finish: the finish answers a done setup", () => {
  assertState(fixture("api-setup-finish"), "done");
});
