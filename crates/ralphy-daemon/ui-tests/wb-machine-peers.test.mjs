// Unit tests for the meter of each peer header: the store `machine`, read
// through the markup of the meter and summary parts, fed with the golden
// fleet frame the daemon's test wrote (fixtures/machine-meter--fleet.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { pageSockets } from "./wb-daemon-fixture.mjs";

const METER_PART = "wb-machine-meter.part.html";
const SUMMARY_PART = "wb-machine-summary.part.html";

// The header of a group in the Projects tree; the ids are the fixture's.
const header = (key, environment = "Ubuntu 24.04") => ({
  key,
  daemon: key,
  local: false,
  header: true,
  environment,
  rows: [],
});
const LIVE = header("01ARZ3NDEKTSV4RRFFQ69G5FB1");
const OFF = header("01ARZ3NDEKTSV4RRFFQ69G5FB2");
const UNSUPPORTED = header("01ARZ3NDEKTSV4RRFFQ69G5FB3");

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function attrOf(markup, cls, attr) {
  const tag = markup.match(new RegExp(`<[^>]*class="(?:[^"]*\\s)?${cls}(?:\\s[^"]*)?"[^>]*>`, "u"));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag[0].match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// A page that got the fleet frame; `at(g)` reads the bindings of the header `g`.
function fleetPage() {
  const sockets = pageSockets();
  const { state, window } = loadShell();
  window.WBDaemon = sockets.d;
  const init = attrOf(partMarkup(METER_PART), "machine-meter", "x-init");
  sockets.withFakes(() => runIn({ $store: state.$store, g: LIVE }, init));
  const ws = sockets.sockets[0];
  sockets.open(ws);
  sockets.push(ws, "machine", "machine.meter", fixture("machine-meter--fleet"));
  const at = (g) => ({ $store: state.$store, g });
  return { at };
}

const shown = (scope, cls) => Boolean(valueIn(scope, attrOf(partMarkup(METER_PART), cls, "x-show")));

test("a live peer header shows its two bars", () => {
  const scope = fleetPage().at(LIVE);
  const markup = partMarkup(METER_PART);
  assert.equal(shown(scope, "machine-meter"), true);
  assert.equal(shown(scope, "machine-meter-off"), false);
  const title = valueIn(scope, attrOf(markup, "machine-meter", ":title"));
  assert.equal(title, "CPU 12 % · Memory 2.0 of 8.0 GB", "the peer's own numbers");
});

test("a disconnected peer header shows Disconnected", () => {
  const scope = fleetPage().at(OFF);
  const markup = partMarkup(METER_PART);
  assert.equal(shown(scope, "machine-meter"), false, "no bar");
  assert.equal(shown(scope, "machine-meter-off"), true);
  assert.match(markup, /machine-meter-off[^>]*>\s*Disconnected\s*</u);
});

test("an unsupported peer header shows no meter", () => {
  const scope = fleetPage().at(UNSUPPORTED);
  assert.equal(shown(scope, "machine-meter"), false);
  assert.equal(shown(scope, "machine-meter-off"), false, "no word and no error text");
});

test("a WSL header names the WSL virtual machine", () => {
  const wsl = { ...LIVE, environment: "WSL: Ubuntu" };
  const page = fleetPage();
  const tip = valueIn(page.at(wsl), attrOf(partMarkup(METER_PART), "machine-meter", ":title"));
  assert.match(tip, /WSL virtual machine/u);
  const plain = valueIn(page.at(LIVE), attrOf(partMarkup(METER_PART), "machine-meter", ":title"));
  assert.doesNotMatch(plain, /WSL/u);
  const summary = attrOf(partMarkup(SUMMARY_PART), "machine-summary-head", ":title");
  assert.match(valueIn(page.at(wsl), summary), /WSL virtual machine/u);
});
