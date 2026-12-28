// Unit tests for the header meter and the load summary: the store `machine`
// (assets/ui/wb-machine-store.ts), read through the markup of the two parts,
// each on the header `g` of the Projects tree's `x-for`. The frames come
// over a fake page socket (wb-daemon-fixture.mjs), and their payload is the
// golden one the daemon's test wrote (fixtures/machine-meter.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { assembledPage, fixture, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { channelsOf, pageSockets } from "./wb-daemon-fixture.mjs";
import { WBFleet } from "../assets/ui/wb-fleet.ts";
import { OWN_ICONS } from "../assets/ui/wb-icon.ts";

const METER_PART = "wb-machine-meter.part.html";
const SUMMARY_PART = "wb-machine-summary.part.html";

// The header of this machine, and of a peer.
const LOCAL = { key: "local", daemon: "", local: true, header: true, environment: "Windows 11", rows: [] };
const PEER = { key: "01XYZ", daemon: "01XYZ", local: false, header: true, environment: "Ubuntu", rows: [] };

// Every tag of `markup` whose class list has `cls`, and the value of `attr` on each.
function attrsOf(markup, cls, attr) {
  const tags = markup.match(new RegExp(`<[^>]*class="(?:[^"]*\\s)?${cls}(?:\\s[^"]*)?"[^>]*>`, "gu")) ?? [];
  assert.ok(tags.length > 0, `the markup has an element of class ${cls}`);
  return tags.map((tag) => {
    const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
    assert.ok(value, `the ${cls} element has ${attr}`);
    return value[1];
  });
}
const attrOf = (markup, cls, attr) => attrsOf(markup, cls, attr)[0];

// The rows the summary lists, read through its `x-for`.
function summaryRows(summary) {
  const list = partMarkup(SUMMARY_PART).match(/x-for="row in ([^"]*)"/u);
  assert.ok(list, "the summary lists its rows");
  return valueIn(summary, list[1]);
}

// A page with the meter of each header in `groups` and the summary of the
// first, on one fake page socket; `send` gives the daemon's meter frame. A
// part's bindings see the page's stores and their header `g`.
function meterPage(groups = [LOCAL]) {
  const sockets = pageSockets();
  const { state, window } = loadShell();
  window.WBDaemon = sockets.d;
  const meters = groups.map((g) => ({ $store: state.$store, g }));
  const summary = { $store: state.$store, g: groups[0] };
  const init = attrOf(partMarkup(METER_PART), "machine-meter", "x-init");
  sockets.withFakes(() => {
    for (const m of meters) runIn(m, init);
  });
  const ws = sockets.sockets[0];
  sockets.open(ws);
  const send = (payload) => sockets.push(ws, "machine", "machine.meter", payload);
  return { meters, meter: meters[0], summary, ws, send };
}

// The golden payload with the local entry changed by `change`.
function frameWith(change) {
  const frame = fixture("machine-meter");
  Object.assign(frame.daemons[0], change);
  return frame;
}

test("a meter frame sets the two bars and the tooltip", () => {
  const { meter, send } = meterPage();
  const markup = partMarkup(METER_PART);
  assert.equal(Boolean(valueIn(meter, attrOf(markup, "machine-meter", "x-show"))), false, "no reading yet");

  send(fixture("machine-meter"));

  assert.equal(Boolean(valueIn(meter, attrOf(markup, "machine-meter", "x-show"))), true);
  const fills = attrsOf(markup, "machine-meter-fill", ":style").map((expr) => valueIn(meter, expr));
  assert.deepEqual(fills, ["height: 37%", "height: 38%"], "CPU, then memory (6 of 16 GiB)");
  assert.equal(valueIn(meter, attrOf(markup, "machine-meter", ":title")), "CPU 37 % · Memory 6.0 of 16.0 GB");
});

test("a high value colors its bar", () => {
  const { meter, send } = meterPage();
  const levels = attrsOf(partMarkup(METER_PART), "machine-meter-fill", ":class");
  const shown = () => levels.map((expr) => valueIn(meter, expr));

  send(fixture("machine-meter"));
  assert.deepEqual(shown(), ["", ""], "37 % and 38 % are plain");
  send(frameWith({ cpu: 85 }));
  assert.deepEqual(shown(), ["is-warn", ""]);
  send(frameWith({ cpu: 96 }));
  assert.deepEqual(shown(), ["is-high", ""]);
});

test("a click on the meter opens and closes the load summary", () => {
  const { meter, summary, send } = meterPage();
  const click = attrOf(partMarkup(METER_PART), "machine-meter", "@click");
  const open = attrOf(partMarkup(SUMMARY_PART), "machine-summary", "x-show");
  send(fixture("machine-meter"));
  assert.equal(Boolean(valueIn(summary, open)), false, "closed at first");

  runIn(meter, click);
  assert.equal(Boolean(valueIn(summary, open)), true, "the first click opens it");
  assert.deepEqual(
    summaryRows(summary).map((r) => [r.label, r.value]),
    [
      ["CPU", "37 %"],
      ["Memory", "38 %"],
    ],
  );
  runIn(meter, click);
  assert.equal(Boolean(valueIn(summary, open)), false, "the second click closes it");

  // Under the header: a sibling after the `.env-group` element, in `.env-block`.
  const page = assembledPage("index.html");
  const block = page.indexOf('class="env-block"');
  const header = page.indexOf('class="env-group"', block);
  const meterAt = page.indexOf(`class="machine-meter"`, header);
  const summaryAt = page.indexOf(`class="machine-summary"`, header);
  assert.ok(page.indexOf('class="peer-state', header) > meterAt, "the state glyph is after the meter");
  const rowsAt = page.indexOf('x-for="p in g.rows"', header);
  assert.ok(header > block && meterAt > header && summaryAt > meterAt && rowsAt > summaryAt);
  const between = page.slice(page.lastIndexOf("<div", header), page.lastIndexOf("<", summaryAt));
  const depth = (between.match(/<div\b/gu) ?? []).length - (between.match(/<\/div>/gu) ?? []).length;
  assert.equal(depth, 0, "the header element ends before the summary starts");
});

// A frame with `used` GiB of a commit limit of 100 GiB.
const commit = (used) => frameWith({ commit: { used: used * 1024 ** 3, limit: 100 * 1024 ** 3 } });

test("the memory row says how much is reserved, and colors it near the limit", () => {
  const { summary, send } = meterPage();
  const part = partMarkup(SUMMARY_PART);
  const reserved = () => {
    const row = summaryRows(summary).find((r) => r.label === "Memory");
    const read = (attr) => valueIn({ row }, attrOf(part, "machine-summary-reserved", attr));
    return [read("x-text"), read(":class")];
  };
  send(commit(89.9));
  assert.deepEqual(reserved(), ["Reserved 89.9 of 100.0 GB", ""]);
  send(commit(90));
  assert.equal(reserved()[1], "is-warn");
  send(commit(94.9));
  assert.equal(reserved()[1], "is-warn");
  send(commit(95));
  assert.equal(reserved()[1], "is-high");
  assert.ok(attrOf(part, "machine-summary-reserved", "title"), "a tip says what reserved is");
});

// Lucide keys its icons by PascalCase name.
const lucide = createRequire(import.meta.url)("../assets/ui/vendor/lucide.min.js").icons;
const pascal = (name) => name.replaceAll(/(?:^|-)(\w)/gu, (_, first) => first.toUpperCase());

// Whether the page can draw the icon `name`.
const drawable = (name) => name in OWN_ICONS || pascal(name) in lucide;

// Whether the summary shows the Reserved line of `row`.
const shown = (row) => valueIn({ row }, attrOf(partMarkup(SUMMARY_PART), "machine-summary-reserved", "x-show"));

test("a machine with swap has a Swap row after the GPU, and no reserved memory", () => {
  const { summary, send } = meterPage();
  const machine = summary.$store.machine;
  const GIB = 1024 ** 3;
  send(frameWith({ swap: { used: GIB, total: 4 * GIB }, commit: null }));
  machine.summaries = { ...machine.summaries, local: fixture("machine-detail") };
  const rows = summaryRows(summary);
  assert.deepEqual(rows.map((r) => r.label), ["CPU", "Memory", "GPU", "Swap", "Network", "Disk C:"]);
  assert.deepEqual(rows.filter((r) => !drawable(r.icon)), [], "each row has an icon the page can draw");
  assert.equal(Boolean(shown(rows[1])), false);
  send(commit(50));
  assert.equal(Boolean(shown(summaryRows(summary)[1])), true);
});

test("an unknown value shows a dash with its reason", () => {
  const { meter, summary, send } = meterPage();
  // The wire word of "not-allowed" (machine/wire.rs).
  send(frameWith({ memory: null, unknown: { memory: "not_allowed" } }));
  const markup = partMarkup(METER_PART);

  const levels = attrsOf(markup, "machine-meter-fill", ":class").map((expr) => valueIn(meter, expr));
  assert.deepEqual(levels, ["", "is-unknown"], "the memory bar is empty, never 0");
  assert.equal(
    valueIn(meter, attrOf(markup, "machine-meter", ":title")),
    "CPU 37 % · Memory — · Not allowed by the system",
  );

  const part = partMarkup(SUMMARY_PART);
  const memory = summaryRows(summary).find((r) => r.label === "Memory");
  assert.equal(valueIn({ row: memory }, attrOf(part, "machine-summary-value", "x-text")), "—");
  assert.equal(valueIn({ row: memory }, attrOf(part, "machine-summary-row", ":title")), "Not allowed by the system");
});

test("one meter channel per page sends its level", () => {
  const { meters, ws } = meterPage([LOCAL, PEER]);
  assert.equal(meters.length, 2, "two headers show a meter");
  const opened = channelsOf(ws, "machine");
  assert.equal(opened.length, 1, "one machine channel for the page");
  const open = ws.sent.find((f) => f.verb === "channel.open" && f.payload.kind === "machine");
  assert.equal(open.payload.level, "meter");
});

test("the local header shows with no project and no peer", () => {
  const self = { daemon_id: "01ME", daemon_name: "anvil", environment: "Windows 11", os: "windows" };
  const groups = WBFleet.fleetGroups([], [], self);
  assert.deepEqual(
    groups.map((g) => [g.key, g.local, g.header, g.environment, g.rows.length]),
    [["local", true, true, "Windows 11", 0]],
  );
});

test("the summary of a header that is gone closes its detail channel", () => {
  const { state, window } = loadShell();
  const closed = [];
  window.WBDaemon = { subscribeMachineDetail: (daemon) => ({ close: () => closed.push(daemon) }) };
  let groups = [LOCAL, PEER];
  state.$store.projects.fleetGroups = () => groups;
  const machine = window.Alpine.store("machine");
  machine.toggleSummary(PEER);
  machine.take(fixture("machine-meter"));
  assert.deepEqual(closed, [], "the header is still shown");

  groups = [LOCAL];
  machine.take(fixture("machine-meter"));
  assert.deepEqual(closed, [PEER.daemon], "its channel closes with the header");
  assert.equal(machine.summaryOpen(PEER), false);
});
