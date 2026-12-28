// Unit tests for the operations of a container (assets/ui/wb-containers-actions.ts), over the
// golden replies of the three verbs. The bindings run from wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { shellOf } from "../assets/ui/wb-containers-actions.ts";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { PANE, binding, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const REPLIES = {
  "engine.container.start": fixture("engine.container.start"),
  "engine.container.stop": fixture("engine.container.stop"),
  "engine.container.restart": fixture("engine.container.restart"),
};

// The buttons as the page shows them; `!` marks one that cannot be clicked.
function buttons({ pane }) {
  assert.match(PANE, /x-for="a in actions\(\)"/u);
  return valueIn(pane, "actions()").map((a) => {
    const off = valueIn(withLocals(pane, { a }), binding(PANE, "containers-action", ":disabled"));
    return a.label + (off ? "!" : "");
  });
}

function click({ pane }, label) {
  const a = valueIn(pane, "actions()").find((one) => one.label === label);
  assert.ok(a, `there is a button ${label}`);
  runIn(withLocals(pane, { a }), binding(PANE, "containers-action", "@click"));
}

const failure = ({ pane }) => valueIn(pane, binding(PANE, "containers-detail-error", "x-text"));

// The detail route answers a container in this state from now on.
function nowIs(page, state) {
  page.detail = { ...page.detail, container: { ...page.detail.container, state } };
}

// Each command waits for `answer`.
function holdCommands(page) {
  const held = { sent: [], answer: null };
  page.command = (command) => {
    held.sent.push(command);
    return new Promise((done) => {
      held.answer = done;
    });
  };
  return held;
}

test("an operation shows its progress and its error", async (t) => {
  const page = await openPage(t);
  const held = holdCommands(page);
  await page.select("shop-db-1");
  assert.deepEqual(buttons(page), ["Restart", "Stop"]);

  click(page, "Stop");
  await flush();
  const { daemon, engine, id } = fixture("api-containers-detail");
  const [{ verb, payload }] = held.sent;
  assert.deepEqual({ verb, payload }, { verb: "engine.container.stop", payload: { daemon, engine, id } });
  assert.deepEqual(buttons(page), ["Restart!", "Stopping…!"]);
  runIn(page.pane, "operate('restart')");
  assert.equal(held.sent.length, 1, "one operation at a time");

  const text = { cause: "the engine refused it with error 409" };
  held.answer({ status: "error", failure: { domain: "daemon", code: "containers-engine-refused", text } });
  await flush();
  const shown = "Could not stop the container: the engine refused it with error 409.";
  assert.equal(failure(page), shown);
  assert.deepEqual(buttons(page), ["Restart", "Stop"]);

  click(page, "Stop");
  await flush();
  assert.equal(failure(page), "", "the next operation takes the error away");
  held.answer({ status: "error", failure: { domain: "daemon", code: "containers-engine-refused", text } });
  await flush();
  assert.equal(failure(page), shown);
  await page.select("cache");
  assert.equal(failure(page), "", "another selection takes it away too");
});

test("an operation of the pane asks for the counts again", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = await openPage(t);
  page.front();
  await page.tab.load();
  await flush();
  t.mock.timers.tick(5000);
  await flush();
  await page.select("shop-db-1");
  const before = page.countReads;
  assert.ok(before > 0);
  t.mock.timers.tick(5000);
  await flush();
  assert.equal(page.countReads, before, "no change, no read");

  page.command = () => REPLIES["engine.container.stop"];
  click(page, "Stop");
  await flush();
  assert.equal(page.countReads, before + 1);
});

test("a restart that did not start the container again says that it is stopped", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  page.command = () => fixture("engine.container.restart--left-stopped");
  click(page, "Restart");
  await flush();
  const shown = "The container is stopped and did not start again: a port of this container is already in use.";
  assert.equal(failure(page), shown);
});

test("a Stop that removes the container is no error", async (t) => {
  const gone = {
    status: "error",
    failure: { domain: "daemon", code: "containers-no-container", text: { cause: "it is gone" } },
  };
  for (const answer of [REPLIES["engine.container.stop"], gone]) {
    const page = await openPage(t);
    await page.select("shop-db-1");
    page.command = () => {
      page.detail = { ...page.detail, state: "no-container", container: undefined };
      return answer;
    };
    click(page, "Stop");
    await flush();
    assert.equal(failure(page), "");
    const note = valueIn(page.pane, binding(PANE, "containers-detail-note", "x-text"));
    assert.equal(note, "This container was removed.");
  }
  // A restart of a container that is gone did not do what was asked.
  const page = await openPage(t);
  await page.select("shop-db-1");
  page.command = () => gone;
  click(page, "Restart");
  await flush();
  assert.equal(failure(page), "Could not restart the container: it is gone.");
});

test("the buttons follow the state of the container", async (t) => {
  const page = await openPage(t);
  const held = holdCommands(page);
  await page.select("shop-db-1");
  for (const [label, progress, state, after] of [
    ["Stop", ["Restart!", "Stopping…!"], "exited", ["Start"]],
    ["Start", ["Starting…!"], "running", ["Restart", "Stop"]],
    ["Restart", ["Restarting…!", "Stop!"], "running", ["Restart", "Stop"]],
  ]) {
    click(page, label);
    await flush();
    // The list, and the state with it, can change before the reply.
    nowIs(page, state);
    await page.tab.load();
    await flush();
    assert.deepEqual(buttons(page), progress, label);
    held.answer(REPLIES[held.sent.at(-1).verb]);
    await flush();
    assert.deepEqual(buttons(page), after, label);
    assert.equal(failure(page), "");
  }
});

// The line under the header about a container that ended.
const ended = ({ pane }) => valueIn(pane, binding(PANE, "containers-detail-ended", "x-text"));
// The rows of Overview with a button that opens the log.
const logRows = ({ pane }) =>
  valueIn(pane, "facts()").filter((f) => valueIn(withLocals(pane, { f }), binding(PANE, "containers-code-logs", "x-show")));

test("a container that ends soon after its start offers its log", async (t) => {
  const page = await openPage(t);
  const { container: running } = page.detail;
  // The container ends `seconds` after its start with `code`, after the reply to the click.
  const after = async (label, code, seconds) => {
    page.detail = { ...page.detail, container: { ...running, state: label === "Start" ? "exited" : "running" } };
    await page.select("cache");
    await page.select("shop-db-1");
    click(page, label);
    page.detail = { ...page.detail, container: running };
    await flush();
    assert.equal(ended(page), "", "it runs");
    const end = { state: "exited", exit_code: code, started: 1000, finished: 1000 + seconds };
    page.detail = { ...page.detail, container: { ...running, ...end } };
    await page.tab.load();
    await flush();
    return [ended(page), logRows(page).map((f) => f.label)];
  };
  page.command = ({ verb }) => REPLIES[verb];
  const line = "The container stopped with code 1.";
  assert.deepEqual(await after("Start", 1, 2), [line, ["Ended"]]);

  // Both buttons open the log, also when it shows already.
  runIn(page.pane, "hold({ on: true })");
  for (const [view, button] of [["overview", "containers-view-logs"], ["logs", "containers-code-logs"]]) {
    runIn(page.pane, `showTab('${view}')`);
    page.tails.length = 0;
    runIn(page.pane, binding(PANE, button, "@click"));
    assert.equal(valueIn(page.pane, "view"), "logs");
    const tailed = page.tails.map(({ target }) => target?.name ?? null);
    assert.deepEqual(tailed, [null, "shop-db-1"], `${view}: the log is read from its start again`);
  }
  runIn(page.pane, "showTab('overview')");

  assert.deepEqual(await after("Restart", 137, 2), ["The container stopped with code 137.", ["Ended"]]);
  assert.deepEqual(await after("Start", 0, 2), ["", []], "code 0 is a good end");
  assert.deepEqual(await after("Start", 1, 11), ["", ["Ended"]], "it worked for some time");
  assert.deepEqual(await after("Stop", 137, 2), ["", ["Ended"]], "the user asked for it");

  await after("Start", 1, 2);
  await page.select("cache");
  assert.equal(ended(page), "", "the line is of the other container");
});

test("an operation belongs to its container", async (t) => {
  const page = await openPage(t);
  const held = holdCommands(page);
  await page.select("shop-db-1");
  click(page, "Stop");
  await flush();
  await page.select("cache");
  assert.deepEqual(buttons(page), ["Restart", "Stop"], "another container is free");
  held.answer({ status: "error", message: "no" });
  await flush();
  assert.equal(failure(page), "", "its error is not of this container");
  await page.select("shop-db-1");
  assert.deepEqual(buttons(page), ["Restart", "Stop"]);
});

test("Shell says which program is missing", async (t) => {
  const page = await openPage(t);
  const opened = [];
  page.window.WBConsole.openShell = (target) => opened.push(target);
  globalThis.WBConsole = page.window.WBConsole;
  t.after(() => delete globalThis.WBConsole);
  const shell = () =>
    ["x-show", ":disabled", ":title"].map((attr) => valueIn(page.pane, binding(PANE, "containers-shell", attr)));
  const press = () => runIn(page.pane, binding(PANE, "containers-shell", "@click"));

  await page.select("shop-db-1");
  assert.deepEqual(shell(), [true, true, "wslc is not installed on this computer."]);
  press();
  assert.deepEqual(opened, []);

  await page.select("cache");
  assert.deepEqual(shell(), [true, false, ""]);
  press();
  const { daemon, engines } = fixture("api-containers").daemons[0];
  const engine = engines.find((one) => one.containers.some((c) => c.name === "cache"));
  const { id } = engine.containers.find((c) => c.name === "cache");
  // The detail route of this page answers the same container for each row.
  const { name } = fixture("api-containers-detail").container;
  assert.deepEqual(opened, [{ daemon, engine: engine.id, container: id, name }]);

  const held = holdCommands(page);
  click(page, "Stop");
  await flush();
  assert.deepEqual(shell(), [true, true, ""], "an operation runs");
  nowIs(page, "exited");
  held.answer(REPLIES["engine.container.stop"]);
  await flush();
  assert.equal(shell()[0], false, "a stopped container has no shell");
});

test("an engine of an older daemon has no Shell button", () => {
  const target = { daemon: "d", engine: "e", id: "c" };
  const shownFor = (engine) => shellOf(target, "running", [{ daemon: "d", engines: [engine] }]).shown;
  assert.equal(shownFor({ id: "e", shell: { state: "ready" } }), true);
  assert.equal(shownFor({ id: "e" }), false);
});
