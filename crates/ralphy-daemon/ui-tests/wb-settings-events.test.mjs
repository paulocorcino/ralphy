// The events section of the Settings dialog: a saved token belongs to one
// server, and the page asks before a change that removes it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent } from "./harness.mjs";
import { eventsNotes, losesToken } from "../assets/ui/wb-settings-events.ts";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

const URL_ITEM = WB_SETTINGS.flatMap((s) => s.items).find((it) => it.key === "events.url");
const OLD = "https://a.example/hook";

const loses = (next, token = "Set") => losesToken(OLD, next, token);
const warns = (address) => eventsNotes(address, "forge").some((n) => n.includes("without encryption"));

test("only another server, or no address, loses a saved token", () => {
  for (const next of ["https://b.example/hook", "http://a.example/hook", "https://a.example:81/", ""]) {
    assert.equal(loses(next), true, next);
    assert.equal(loses(next, "Not set"), false, next);
  }
  for (const next of ["https://A.example:443/other", "not an address"]) assert.equal(loses(next), false, next);
});

// The dialog over a daemon that keeps the URL and removes the token as the CLI
// does. `answer` is what the operator says to the question.
// `next` is the typed address; an `old` daemon keeps the token.
async function openDialog(answer, { next = "https://b.example/hook", old = false } = {}) {
  const { scope: s, shell, window } = loadComponent("wbSettingsDialog");
  const config = { "events.url": OLD, "events.token": null };
  const [asked, said] = [[], []];
  shell.$store.modals.toast = (message) => said.push(message);
  shell.$store.projects.setOpen("o/a");
  shell.$store.modals.askConfirm = (question) => {
    asked.push(`${question.title} ${question.message}`);
    return Promise.resolve(answer(shell));
  };
  window.WBDaemon.observe = (verb, { value }) => {
    if (verb !== "config.get") config["events.url"] = verb === "config.set" ? value : null;
    if (verb !== "config.get" && losesToken(OLD, value, "Set") && !old) config["events.token"] = null;
    return Promise.resolve({ status: "ok", config });
  };
  await s.readSettings();
  // Saved in a terminal after the page read the settings.
  config["events.token"] = "****6789";
  const el = { type: "text", value: next };
  await s.changeSetting(URL_ITEM, el);
  return { s, el, asked, said, config };
}

test("a change of server asks, then the page shows that the token is gone", async () => {
  const { s, el, asked } = await openDialog(() => true);
  assert.equal(asked.length, 1);
  assert.match(asked[0], /The saved token will be removed\. .*ralphy config set events\.token/u);
  assert.equal(el.value, "https://b.example/hook");
  assert.equal(s.settings["events.token"], "Not set");
});

test("another path of the same server asks nothing and keeps the token", async () => {
  const { s, asked, config } = await openDialog(() => false, { next: "https://a.example/other" });
  assert.deepEqual(asked, []);
  assert.equal(config["events.url"], "https://a.example/other");
  assert.equal(s.settings["events.token"], "Set");
});

test("an emptied address asks before the events and the token go", async () => {
  const { s, asked } = await openDialog(() => true, { next: "" });
  assert.deepEqual(asked, ["Turn the events off? The saved token will be removed."]);
  assert.deepEqual([s.settings["events.url"], s.settings["events.token"]], ["", "Not set"]);
});

test("a token that an older daemon kept is not shown as removed", async () => {
  const { s, said } = await openDialog(() => true, { old: true });
  assert.equal(s.settings["events.token"], "Set");
  assert.match(said.join(), /^The saved token was not removed/u);
});

test("a refused change of server saves nothing and shows the stored address", async () => {
  const { s, el, config } = await openDialog(() => false);
  assert.equal(config["events.url"], OLD);
  assert.equal(el.value, OLD);
  assert.equal(s.settings["events.token"], "Set");
});

test("an answer given after another project opened saves nothing", async () => {
  const { config } = await openDialog((shell) => {
    shell.$store.projects.setOpen("o/b");
    return true;
  });
  assert.equal(config["events.url"], OLD);
});

test("the notes name the machine that sends, and warn of an address with no encryption", () => {
  assert.match(eventsNotes(OLD, "forge").join("\n"), /from forge\.[^]*on forge: ralphy config set/u);
  for (const url of ["http://sink.example/hook", "http://127.example/x"]) assert.equal(warns(url), true, url);
  assert.deepEqual(eventsNotes("", "forge").length, 1, "no address: no claim that events are sent");
  for (const quiet of [OLD, "", "http://localhost:9/x", "http://127.0.0.1/x"]) assert.equal(warns(quiet), false, quiet);
});
