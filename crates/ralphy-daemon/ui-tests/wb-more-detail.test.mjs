// Unit tests for the words of an engine beside the cause of an error
// (assets/ui/wb-more-detail.ts), and for the places of the Containers tab that show them. The
// bindings run from wb-containers.part.html and wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { drawMoreDetail } from "../assets/ui/wb-more-detail.ts";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { LIST, PANE, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const WORDS = "listen tcp 0.0.0.0:8080:\n  <b>bind</b>: address already in use";

function box() {
  const el = {
    children: [],
    attributes: {},
    addEventListener: (_type, fn) => (el.click = fn),
    setAttribute: (name, value) => (el.attributes[name] = value),
    replaceChildren: (...kids) => (el.children = kids),
  };
  return el;
}

function fakeDocument(t) {
  const before = globalThis.document;
  globalThis.document = { ...before, createElement: () => box() };
  t.after(() => (globalThis.document = before));
}

// The button, whether it says that it is open, and the text when it shows.
function shown({ children: [button, said] }) {
  if (button === undefined) return [];
  return [button.textContent, button.attributes["aria-expanded"], said.hidden ? "" : said.textContent];
}

const CLOSED = ["More detail", "false", ""];
const OPEN = ["Less detail", "true", WORDS];

test("the words of an engine open and close beside the cause", (t) => {
  fakeDocument(t);
  const el = box();
  drawMoreDetail(el, "");
  assert.deepEqual(shown(el), [], "with no words there is no button");
  drawMoreDetail(el, WORDS);
  assert.deepEqual(shown(el), CLOSED);
  el.children[0].click();
  assert.deepEqual(shown(el), OPEN);
  drawMoreDetail(el, WORDS);
  assert.deepEqual(shown(el), OPEN, "the same words read again");
  el.children[0].click();
  assert.deepEqual(shown(el), CLOSED);
  el.children[0].click();
  drawMoreDetail(el, `${WORDS}!`);
  assert.deepEqual(shown(el), CLOSED, "other words");
  drawMoreDetail(el, "");
  assert.deepEqual(shown(el), []);
});

// What each `more` of `markup` shows now, its words open.
function words(markup, scope) {
  const calls = [...markup.matchAll(/x-effect="(more\([^"]*\))"/gu)].map((m) => m[1]);
  return calls.map((call) => {
    const $el = box();
    runIn(withLocals(scope, { $el }), call);
    $el.children[0]?.click();
    return shown($el)[2] ?? "";
  });
}

// The boxes of the pane itself: its operation, its read and its values. The read of Origin and
// Network has its own.
const OWN = PANE.split('class="containers-read"')[0];

test("each error of the Containers tab has the words of its engine", async (t) => {
  const page = await openPage(t);
  fakeDocument(t);
  await page.select("shop-db-1");
  assert.deepEqual(words(OWN, page.pane), ["", "", ""]);

  const reply = fixture("engine.container.start--port-in-use");
  page.command = () => reply;
  runIn(page.pane, "operate('restart')");
  await flush();
  assert.equal(
    valueIn(page.pane, "failure"),
    "Could not restart the container: a port of this container is already in use.",
  );
  assert.deepEqual(words(OWN, page.pane), [reply.engine_text, "", ""]);

  page.detail = { ...page.detail, state: "not-read", failure: { state: "stopped", engine_text: WORDS } };
  runIn(page.pane, "reread()");
  await flush();
  assert.deepEqual(words(OWN, page.pane), [reply.engine_text, WORDS, ""]);
  await page.select("cache");
  assert.deepEqual(words(OWN, page.pane), ["", WORDS, ""], "another container has no failed operation");

  const daemons = structuredClone(fixture("api-containers").daemons);
  const stopped = daemons[0].engines.find((one) => one.state === "stopped");
  stopped.engine_text = WORDS;
  page.tab.daemons = daemons;
  const engines = valueIn(page.tab, "hosts()").flatMap((h) => h.engines);
  const said = engines.flatMap((e) => words(LIST, withLocals(page.tab, { e })));
  assert.deepEqual(said.filter(Boolean), [WORDS], "only the engine that said it");
});
