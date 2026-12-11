// Unit tests for the view of a vault entry (assets/ui/wb-vault-view.ts).
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, partMarkup, valueIn } from "./harness.mjs";
import { WBMonaco } from "../assets/ui/wb-monaco.ts";
import { PART, REAL_MONACO, bindingOf, viewed } from "./vault-page.mjs";

after(() => {
  Object.assign(WBMonaco, REAL_MONACO);
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

test("a text entry opens read-only", async () => {
  const page = await viewed({ "vault.read": fixture("vault.read") });
  assert.equal(page.built.editors.length, 1);
  const [options] = page.built.editors;
  assert.equal(options.readOnly, true);
  assert.equal(options.model.value, "TOKEN=new\n");
  assert.equal(page.view.isText(), true);
  assert.equal(page.view.title(), "config/app.env");
});

test("closing the modal lets go of the shown entry and its editor", async () => {
  const page = await viewed({ "vault.read": fixture("vault.read") });
  const [model] = page.built.models;
  page.dialog.close();
  assert.equal(page.store.viewed, null);
  // The markup's effect runs `sync` when the shown entry changes.
  page.view.sync();
  assert.equal(model.disposed, true);
});

test("the compare icon of a version shows it beside the version shown", async () => {
  const [older, newer] = fixture("vault.read").versions;
  const texts = { [older.hash]: "TOKEN=old\n", [newer.hash]: "TOKEN=new\n" };
  const page = await viewed({
    "vault.read": (payload) => {
      const hash = payload.hash ?? newer.hash;
      return { ...fixture("vault.read"), hash, text: texts[hash] };
    },
  });
  const shown = page.view.versions().find((v) => page.view.isShownVersion(v));
  const other = page.view.versions().find((v) => !page.view.isShownVersion(v));
  assert.equal(page.view.canCompareWith(shown), false, "the shown version has no compare icon");
  assert.equal(page.view.canCompareWith(other), true);
  await page.view.compareWith(other);
  assert.equal(page.built.diffs.length, 1);
  const models = page.built.diffs[0].models();
  assert.equal(models.original.value, "TOKEN=old\n");
  assert.equal(models.modified.value, "TOKEN=new\n");
  assert.equal(page.view.comparing, true);
});

test("a binary entry shows size hash and dates with restore and download and no compare", async () => {
  const read = fixture("vault.read--binary");
  const page = await viewed({ "vault.read": read });
  assert.equal(page.built.editors.length, 0);
  assert.equal(page.view.isBinary(), true);
  assert.equal(page.view.sizeText(), "Size: 5 bytes");
  assert.equal(page.view.hashText(), `Hash: ${read.hash}`);
  assert.match(page.view.timeText(), /^Saved: .*2026/u);
  const shown = (label) => valueIn(page.view, bindingOf(label, "x-show"));
  assert.equal(page.view.versions().some((v) => page.view.canCompareWith(v)), false);
  assert.equal(shown("Download"), true);
  assert.equal(page.restore.shown(), true);
  assert.match(partMarkup(PART), /@click="restore\(\)"[^>]*>Restore<\/button>/u);
});
