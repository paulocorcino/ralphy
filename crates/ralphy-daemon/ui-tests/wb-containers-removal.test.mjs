// The replies of a removal (assets/ui/wb-containers-removal-wire.d.ts), as the daemon wrote them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

const key = ({ kind, id }) => `${kind} ${id}`;

test("what a plan selects is offered, and a named volume is not selected", () => {
  const plan = fixture("api-containers-removal");
  assert.equal(plan.state, "ready");
  const selected = plan.items.filter((item) => item.selected);
  assert.ok(selected.every((item) => item.offered));
  assert.deepEqual(selected.map((item) => key(item)), [`container ${"c".repeat(64)}`, `volume ${"a".repeat(64)}`]);
  const [image] = plan.items.filter((item) => item.kind === "image");
  assert.deepEqual(image.tags, ["app:1"], "the verb gets the tags back");
});

test("a removal names each item once: gone, kept with why, or unknown", () => {
  const replies = {
    container: fixture("engine.container.remove"),
    project: fixture("engine.compose.remove"),
    image: fixture("engine.image.remove"),
  };
  for (const [target, { status, removed, kept, unknown }] of Object.entries(replies)) {
    assert.equal(status, "ok");
    const named = [...removed, ...kept, ...unknown].map((item) => key(item));
    assert.equal(new Set(named).size, named.length, target);
    assert.ok(kept.every((item) => typeof item.why === "string"), target);
  }
  assert.deepEqual(replies.container.kept.map((item) => item.why), ["changed"]);
});
