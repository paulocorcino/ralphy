// Unit tests for the Cloud storage row of the vault modal (assets/ui/wb-vault-cloud.ts). Node runs no
// Alpine over the markup, so a test reads a binding from the part and runs it on the scope.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup, valueIn } from "./harness.mjs";
import { bound, cloudOf, minutesAgo, page, tick } from "./vault-cloud-page.mjs";
import { momentTime } from "../assets/ui/wb-time.ts";

const PART = "wb-vault-dialog.part.html";

// The row in the foot of the modal: its opening tag and its body.
const sectionMarkup = () => {
  const html = partMarkup(PART);
  const foot = html.slice(html.indexOf('<div class="modal-foot">'));
  const m = foot.match(/<div class="vault-cloud"([^>]*)>([\s\S]*?)\n\s*<\/div>/u);
  assert.ok(m, `no Cloud storage row in the foot of ${PART}`);
  return { open: m[1], body: m[2] };
};

const isShown = (row) => Boolean(valueIn(row, bound(sectionMarkup().open, "x-show")));
const rowText = (row) =>
  valueIn(row, bound(sectionMarkup().body.match(/<span class="vault-cloud-state"[^>]*>/u)[0], "x-text"));
const retry = () => sectionMarkup().body.match(/<button class="vault-cloud-retry"[^>]*>/u)[0];
const sendNow = () => sectionMarkup().body.match(/<button class="head-act vault-cloud-send"[^>]*>/u)[0];
const shows = (row, button) => Boolean(valueIn(row, bound(button, "x-show")));

test("the vault modal hides the cloud row without a provider", async () => {
  const { row } = await page(cloudOf({ available: false, vault_id: null }));
  assert.equal(isShown(row), false);
});

test("the vault modal shows when the vault was sent", async () => {
  const { row } = await page(cloudOf({ state: "sent", sent_at: minutesAgo(3) }));
  assert.equal(isShown(row), true);
  assert.equal(rowText(row), "Sent 3 minutes ago");
});

test("the row names the feature, and the send icon forces a send while the copy is fine", async () => {
  const { row } = await page(cloudOf({ state: "sent", sent_at: minutesAgo(3) }));
  assert.match(sectionMarkup().body, /<span class="vault-cloud-label">Cloud storage<\/span>/u);
  assert.doesNotMatch(partMarkup(PART), /Do not send/u);
  assert.equal(shows(row, retry()), false);
  assert.equal(shows(row, sendNow()), true);
});

test("the send icon sends the vault and cannot be clicked again while it sends", async () => {
  const answer = {
    status: "ok",
    cloud: cloudOf({ state: "sent", sent_at: new Date().toISOString() }),
  };
  const { row, calls, gate } = await page(cloudOf(), answer);
  assert.equal(rowText(row), "Not sent yet");
  assert.match(sectionMarkup().body, /x-icon="'cloud-upload'"><\/svg><\/button>/u);
  assert.equal(shows(row, sendNow()), true);
  assert.equal(shows(row, retry()), false);
  const running = valueIn(row, bound(sendNow(), "@click"));
  await tick();
  assert.equal(Boolean(valueIn(row, bound(sendNow(), ":disabled"))), true);
  void valueIn(row, bound(sendNow(), "@click"));
  await tick();
  assert.deepEqual(
    calls.filter((c) => c.verb === "vault.cloud.send").map((c) => c.payload),
    [{ repo: "o/r" }],
    "a second click while the send runs sends nothing",
  );
  gate.release();
  await running;
  assert.equal(rowText(row), "Sent a moment ago");
  assert.equal(Boolean(valueIn(row, bound(sendNow(), ":disabled"))), false);
});

test("the send icon shows for a change that waits, and not with the switch off", async () => {
  const since = "2026-12-14T09:00:00Z";
  const waiting = await page(
    cloudOf({ state: "sent", sent_at: minutesAgo(90), pending_since: since }),
  );
  assert.equal(shows(waiting.row, sendNow()), true);
  const off = await page(cloudOf({ excluded: true }));
  assert.equal(shows(off.row, sendNow()), false);
});

test("try again after a failed send sends the vault and shows it is sending", async () => {
  const now = new Date().toISOString();
  const answer = { status: "ok", cloud: cloudOf({ state: "sent", sent_at: now }) };
  const { row, calls, gate } = await page(cloudOf({ state: "failed", error: "Full." }), answer);
  assert.equal(Boolean(valueIn(row, bound(retry(), "x-show"))), true);
  const click = bound(retry(), "@click");
  const running = valueIn(row, click);
  await tick();
  const sent = calls.filter((c) => c.verb === "vault.cloud.send");
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].payload, { repo: "o/r" });
  assert.match(rowText(row), /^Sending/u);
  gate.release();
  await running;
  assert.equal(rowText(row), "Sent a moment ago");
  assert.equal(Boolean(valueIn(row, bound(retry(), "x-show"))), false);
});

test("the vault modal shows a failed send with its reason", async () => {
  const { row } = await page(cloudOf({ state: "failed", error: "The storage is full." }));
  assert.equal(rowText(row), "Failed: The storage is full.");
});

test("the vault modal says since when a change is pending", async () => {
  const since = "2026-12-14T09:00:00Z";
  const { row } = await page(cloudOf({ state: "sent", sent_at: minutesAgo(90), pending_since: since }));
  assert.equal(rowText(row), `Pending since ${momentTime(since)}`);
});

const switchBox = () => sectionMarkup().body.match(/<input\b[^>]*>/u)[0];

test("turning the switch off excludes the checkout from sending", async () => {
  const { row, calls } = await page(cloudOf());
  const box = switchBox();
  assert.equal(Boolean(valueIn(row, bound(box, ":checked"))), true);
  await valueIn(row, bound(box, "@change"));
  const sent = calls.filter((c) => c.verb === "vault.cloud.exclude");
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].payload, { repo: "o/r", excluded: true });
  assert.equal(Boolean(valueIn(row, bound(box, ":checked"))), false);
  assert.equal(rowText(row), "Off");
});

test("with the vault copies off in Settings the switch is off and cannot turn on", async () => {
  const { row } = await page(cloudOf({ vault_space: false }));
  const box = switchBox();
  assert.equal(Boolean(valueIn(row, bound(box, ":checked"))), false);
  assert.equal(Boolean(valueIn(row, bound(box, ":disabled"))), true);
  assert.equal(rowText(row), "Off in Settings");
});
