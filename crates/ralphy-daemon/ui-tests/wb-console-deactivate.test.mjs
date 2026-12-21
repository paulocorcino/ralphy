// The shared reply of a deactivation, as the Rust route test wrote it
// (fixtures/api-sessions-deactivate.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("the deactivate reply says the console was deactivated", () => {
  assert.deepEqual(fixture("api-sessions-deactivate"), { deactivated: true });
});
