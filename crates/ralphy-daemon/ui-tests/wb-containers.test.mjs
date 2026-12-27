// The shared replies of the containers view: `api-containers` and `containers.enable`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("an engine that is not ready shows no container", () => {
  const engines = fixture("api-containers").daemons.flatMap((daemon) => daemon.engines);
  const [ready, other] = [true, false].map((is) => engines.filter((e) => (e.state === "ready") === is));
  assert.ok(ready.length > 0 && ready.every((e) => e.id && e.containers.length > 0));
  assert.ok(other.length > 0 && other.every((e) => e.id === null && e.containers.length === 0));
});

test("the containers switch answers what the daemon keeps", () => {
  assert.deepEqual(fixture("containers.enable"), { status: "ok", enabled: false });
});
