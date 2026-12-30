// Unit tests for the cloud kinds of the attention list (assets/ui/wb-attention-kinds.ts): the
// rows the daemon raises for a failed send and a full drive (`attention/cloud.rs`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, partMarkup } from "./harness.mjs";
import { wbAttention } from "../assets/ui/wb-attention.ts";

const row = (kind, detail) => ({
  ...fixture("api-attention").requests[0],
  id: "cloud:0b8c6f3e-2d4a-4f6b-9c1e-7a5d3b2e1f00",
  kind,
  console: undefined,
  detail,
  dismissable: true,
});

test("the attention list shows a failed send and a full drive", () => {
  const data = wbAttention();
  const projects = { liveSessions: [], projects: [], fleetPeers: [], fleetThis: null };
  data.$store = { projects };
  const failed = row("cloud-send-failed", "agents/a1: the network is down");
  const full = row("cloud-quota-full", "the Google Drive is full");
  assert.equal(data.kindOf(failed), "A vault was not sent");
  assert.equal(data.kindOf(full), "The Google Drive is full");
  for (const request of [failed, full]) {
    assert.equal(data.actionOf(request), "none", request.kind);
    assert.equal(data.dotOf(request), "", request.kind);
  }
  assert.match(data.subOf(failed), /A vault was not sent · agents\/a1: the network is down$/u);
  assert.match(partMarkup("wb-attention.part.html"), /x-text="subOf\(r\)"/u);
});

test("the attention list shows a vault that nobody sent for a day", () => {
  const data = wbAttention();
  const waits = fixture("api-attention--cloud-no-sender").requests[0];
  assert.equal(waits.kind, "cloud-no-sender");
  assert.equal(data.kindOf(waits), "A vault waits to be sent");
  assert.equal(data.actionOf(waits), "none");
  assert.equal(data.dotOf(waits), "");
  assert.equal(waits.detail, "a change of the vault waits to be sent, and no daemon sends it");
});

test("the attention list names a cloud conflict", () => {
  const data = wbAttention();
  const conflict = row("cloud-conflict", "agents/a1: laptop, desktop");
  assert.equal(data.kindOf(conflict), "A vault has two versions in conflict");
  assert.equal(data.actionOf(conflict), "none");
  assert.equal(data.dotOf(conflict), "");
  assert.match(conflict.detail, /agents\/a1.*laptop.*desktop/u);
});

test("the only-here request names the project and opens the vault modal", () => {
  const sent = [];
  globalThis.window = { dispatchEvent: (e) => sent.push([e.type, e.detail]) };
  const data = wbAttention();
  const request = fixture("api-attention--vault-only-here").requests[0];
  data.$store = {
    projects: {
      liveSessions: [],
      projects: [{ slug: request.repo, name: "plain" }],
      repoRef: (p) => p.slug,
    },
  };
  assert.equal(request.kind, "vault-only-here");
  assert.equal(data.nameOf(request), "plain");
  assert.equal(data.kindOf(request), "This vault is only on this computer");
  assert.equal(data.actionOf(request), "vault");
  assert.equal(data.actionTitle(request), "Open the vault");
  assert.equal(data.actionTitle({ ...request, kind: "vault-password-check" }), "Open the vault password check");
  data.act(request);
  assert.deepEqual(sent, [["workbench:vault-check", { repo: request.repo, checkout: "" }]]);
  delete globalThis.window;
});
