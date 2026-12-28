// Unit tests for the detail pane of the Containers tab (assets/ui/wb-containers-detail.ts), over
// the golden replies `api-containers` and `api-containers-detail`. The bindings run from
// wb-containers.part.html and wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, runIn, valueIn } from "./harness.mjs";
import { LIST, PANE, binding, listen, openPage, withLocals } from "./wb-containers-page.mjs";
import { commandBytes, flush, onChannel, pageSockets } from "./wb-daemon-fixture.mjs";

const MASK = "••••••••";

const fact = (page, label) => valueIn(page.pane, "facts()").find((f) => f.label === label)?.text;
const shown = (page) => Boolean(valueIn(page.pane, binding(PANE, "containers-detail", "x-show")));

test("selecting a container opens its detail", async (t) => {
  const page = await openPage(t);
  assert.equal(shown(page), false);
  await page.select("shop-db-1");
  const { daemon, engine, id } = fixture("api-containers-detail");
  assert.deepEqual(page.sent, [`/api/containers/detail?daemon=${daemon}&engine=${engine}&id=${id}`]);
  assert.equal(shown(page), true);
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-name", "x-text")), "shop-db-1");
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-state", "x-text")), "Running");
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-health", "x-text")), "Healthy");
  assert.match(
    valueIn(page.pane, binding(PANE, "containers-detail-place", "x-text")),
    /Windows 11 · .+ Linux · shop \/ db · aaaaaaaaaaaa$/u,
  );
  assert.equal(fact(page, "Image"), "postgres:17");
  assert.equal(fact(page, "Command"), `docker-entrypoint.sh ${MASK}`);
  assert.equal(fact(page, "Restart"), "on-failure (at most 5) · restarted 2 times");
  assert.match(fact(page, "Health"), /^every 10 s · last OK /u);
  assert.equal(fact(page, "Limits"), "CPU 1.5 · Memory 512 MB · Processes 200");
  assert.deepEqual(valueIn(page.pane, "mounts()"), [
    { source: MASK, destination: "/etc/postgres", mode: "bind · ro" },
    { source: "shop_data", destination: "/var/lib/postgresql/data", mode: "volume · rw" },
  ]);

  // The list changed and the engine no longer has the container.
  page.detail = { ...page.detail, state: "no-container", container: undefined };
  await page.tab.load();
  await flush();
  assert.equal(page.sent.length, 2, "a new list reads the detail again");
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-note", "x-text")), "This container was removed.");
  assert.deepEqual(valueIn(page.pane, "facts()"), []);
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-name", "x-text")), "shop-db-1");
});

test("Overview says that a container is removed when it stops", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  assert.equal(fact(page, "Stop"), undefined);
  page.detail = { ...page.detail, container: { ...page.detail.container, auto_remove: true } };
  await page.tab.load();
  await flush();
  assert.equal(fact(page, "Stop"), "Removed when it stops");
});

test("an environment value is a mark of one length", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  assert.match(PANE, /x-for="v in environment\(\)"/u);
  const rows = valueIn(page.pane, "environment()").map((v) => {
    const scope = withLocals(page.pane, { v });
    return [
      valueIn(scope, binding(PANE, "containers-env-name", "x-text")),
      valueIn(scope, binding(PANE, "containers-env-value", "x-text")),
    ];
  });
  assert.deepEqual(rows, [
    ["POSTGRES_PASSWORD", MASK],
    ["PATH", MASK],
    ["EMPTY", MASK],
    ["NO_VALUE", "—"],
  ]);
});

test("Back returns from the detail to the list", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  const row = () => {
    const [h] = valueIn(page.tab, "hosts()");
    const e = h.engines.find((one) => one.groups.some((g) => g.rows.some((c) => c.name === "shop-db-1")));
    const c = e.groups.flatMap((g) => g.rows).find((one) => one.name === "shop-db-1");
    return valueIn(withLocals(page.tab, { h, e, c }), binding(LIST, "container-row", ":class"));
  };
  assert.equal(row(), "selected");
  runIn(page.pane, binding(PANE, "containers-detail-close", "@click"));
  assert.equal(shown(page), false);
  assert.equal(row(), "");
});

test("the pane expands over the list, and Close brings the list back", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  const wide = () => valueIn(page.pane, binding(PANE, "containers-detail", ":class")).wide;
  const click = (name) => runIn(page.pane, binding(PANE, name, "@click"));
  assert.equal(wide(), false);
  click("containers-detail-wide");
  assert.equal(wide(), true);
  click("containers-detail-wide");
  assert.equal(wide(), false);
  click("containers-detail-wide");
  click("containers-detail-close");
  assert.equal(wide(), false);
});

test("the pane asks for a log only on Logs while the tab is in front", async (t) => {
  const page = await openPage(t);
  const sockets = pageSockets();
  page.window.WBDaemon = sockets.d;
  sockets.withFakes(() => runIn(page.tab, "hold()"));
  await page.select("shop-db-1");
  const last = () => page.tails.at(-1).target?.id ?? null;
  assert.equal(last(), null, "Overview follows no log");
  runIn(page.pane, binding(PANE, "containers-tab-logs", "@click"));
  assert.equal(last(), fixture("api-containers-detail").id);
  assert.equal(page.tails.at(-1).running, true);
  sockets.withFakes(() => runIn(page.tab, "drop()"));
  assert.equal(last(), null, "the Containers tab is not in front");
});

test("a log that ended opens again when a later read says that the container runs", async (t) => {
  const page = await openPage(t);
  const sockets = pageSockets();
  page.window.WBDaemon = sockets.d;
  const logs = loadComponent("wbContainersLogs", { from: page.shell }).scope;
  listen(page.window, PANE.split("containers-logs-host")[1], logs);
  sockets.withFakes(() => runIn(page.tab, "hold()"));
  const [ws] = sockets.sockets;
  sockets.open(ws);
  await page.select("shop-db-1");
  sockets.withFakes(() => runIn(page.pane, binding(PANE, "containers-tab-logs", "@click")));
  const opens = () => ws.sent.filter((f) => f.verb === "channel.open" && f.payload.level === "logs");
  assert.equal(opens().length, 1);

  const running = page.detail;
  const answers = [];
  // The next read of the detail, which waits for its answer.
  const nextRead = () => {
    page.detail = new Promise((answer) => { answers.push(() => answer(running)); });
  };
  const answer = (n) =>
    sockets.withFakesAsync(async () => {
      answers[n]();
      await flush();
    });
  nextRead();
  await page.tab.load();
  await flush();
  nextRead();
  const reads = page.sent.length;
  const end = commandBytes({ id: 0, verb: "containers.log.end", payload: fixture("containers-log-end") });
  sockets.withFakes(() => ws.onmessage({ data: onChannel(opens()[0].payload.channel, end).buffer }));
  assert.equal(page.sent.length, reads + 1, "the end reads the detail again");
  await answer(0);
  assert.equal(opens().length, 1, "a read from before the end says nothing");
  await answer(1);
  assert.equal(opens().length, 2);
});
