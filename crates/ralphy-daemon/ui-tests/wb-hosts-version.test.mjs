// The Ralphy version in a row of the Hosts dialog.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent, partMarkup } from "./harness.mjs";

test("a host row prints the version the host gave, and nothing before it did", () => {
  const { scope } = loadComponent("wbHostsDialog", { magics: { $nextTick: () => {} } });
  assert.equal(scope.hostRowVersion({ name: "vps", version: "v0.1.0-rc.50" }), "v0.1.0-rc.50");
  assert.equal(scope.hostRowVersion({ name: "vps" }), "");
  assert.match(partMarkup("wb-hosts-dialog.part.html"), /x-text="hostRowVersion\(h\)"/u);
});
