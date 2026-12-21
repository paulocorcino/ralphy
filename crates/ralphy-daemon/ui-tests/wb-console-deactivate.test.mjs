// The shared replies of a deactivation and of the main action of an inactive
// console, as the Rust route tests wrote them (fixtures/api-sessions-deactivate.json,
// fixtures/api-sessions-action.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("the deactivate reply says the console was deactivated", () => {
  assert.deepEqual(fixture("api-sessions-deactivate"), { deactivated: true });
});

test("the action reply names what a click on an inactive console does", () => {
  assert.deepEqual(fixture("api-sessions-action"), { action: "continue" });
});
