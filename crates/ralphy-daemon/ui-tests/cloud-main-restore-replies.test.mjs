// The replies a peer gives its main daemon for a restore the operator started, which the
// daemon's tests pin in `fixtures/api-cloud-storage-main-install.json` and
// `fixtures/api-cloud-storage-main-restore-entry.json`: the main daemon passes them on to the
// page as the replies of its own install and restore-entry.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("the replies of a restore on a peer keep their fields", () => {
  const installed = fixture("api-cloud-storage-main-install");
  assert.equal(typeof installed.installed, "string");
  assert.ok("backup" in installed, "the install names the backup it kept");
  assert.ok(
    installed.backup === null || typeof installed.backup === "string",
    String(installed.backup),
  );

  const restored = fixture("api-cloud-storage-main-restore-entry");
  assert.equal(typeof restored.restored, "boolean");
  assert.ok("ask" in restored, "the reply says what it waits for");
  assert.ok(restored.ask === null || restored.ask === "overwrite", String(restored.ask));
  assert.equal(typeof restored.target, "string");
});

test("the restore targets keep their fields", () => {
  const { targets } = fixture("api-cloud-storage-targets");
  assert.ok(Array.isArray(targets));
  const [here, onPeer] = targets;
  assert.equal(here.daemon_id, null, "a project of this daemon has no daemon id");
  assert.equal(typeof onPeer.daemon_id, "string");
  for (const target of targets) {
    for (const field of ["host", "repo", "label"]) {
      assert.equal(typeof target[field], "string", field);
    }
  }
});
