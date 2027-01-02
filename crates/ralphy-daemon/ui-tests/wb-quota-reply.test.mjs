// The quota reply the daemon's test pins in `fixtures/api-quota.json`: the fields the
// Consoles menu ring reads. A field renamed in the daemon fails its Rust test first, then here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("api-quota: an enabled reply lists each agent with its reading and its ring", () => {
  const reply = fixture("api-quota");
  assert.equal(reply.enabled, true);
  assert.deepEqual(
    reply.agents.map((a) => a.agent),
    ["antigravity", "claude", "codex", "copilot", "grok"],
  );
  const row = reply.agents.find((a) => a.agent === "codex");
  assert.equal(row.reading_now, false);
  assert.equal(typeof row.reading.taken_at, "string");
  assert.equal(typeof row.reading.ring.percent, "number");
  assert.equal(row.reading.ring.five_hour_full, false);
  assert.equal(row.reading.refused, false);
  assert.ok(Array.isArray(row.reading.limits));
  assert.equal(typeof row.reading.limits[0].used_percent, "number");
});
