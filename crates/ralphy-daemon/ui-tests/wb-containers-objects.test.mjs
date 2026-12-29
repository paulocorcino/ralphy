// The Images, Volumes and Networks lists of the Containers tab
// (assets/ui/wb-containers-objects.ts, -objects-view.ts), over the golden replies of the daemon.
// The bindings run from wb-containers.part.html and wb-containers-objects.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { LIST, OBJECTS, binding, objectsPage } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const labels = (page) => valueIn(page.tab, "segments()").map((s) => s.label);

test("the header counts the four lists", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = await objectsPage(t);
  assert.deepEqual(labels(page), ["Containers 8", "Images", "Volumes", "Networks"]);
  assert.equal(page.countReads, 0, "the view is not shown");
  page.front();
  await page.tab.load();
  await flush();
  assert.deepEqual(labels(page), ["Containers 8", "Images 10", "Volumes 6", "Networks 6"]);
  assert.deepEqual(page.asked, [], "no list is read before it is shown");

  // An engine that gave no number of its images: no number, not 0. The old one stays
  // until the next read of the counts.
  delete page.counts.daemons[0].engines[0].counts.images;
  await page.tab.load();
  await flush();
  assert.equal(labels(page)[1], "Images 10");
  t.mock.timers.tick(5000);
  await flush();
  assert.deepEqual(labels(page), ["Containers 8", "Images", "Volumes 6", "Networks 6"]);

  // A list that is read gives its own number.
  page.objects.networks.daemons[0].engines[0].networks.pop();
  await page.show("networks");
  assert.equal(labels(page)[3], "Networks 5");
});

test("Unused keeps what no container uses", async (t) => {
  const page = await objectsPage(t, "images");
  const unused = async () => {
    const button = LIST.split("<").find((tag) => tag.includes('@click="setUnused(true)"'));
    runIn(page.tab, button.match(/@click="([^"]*)"/u)[1]);
    await flush();
  };
  const seg = () => [valueIn(page.tab, "allObjectsLabel()"), valueIn(page.tab, "unusedLabel()")];
  assert.deepEqual(seg(), ["All 10", "Unused 4"]);
  assert.equal(page.rows().length, 5);
  await unused();
  assert.deepEqual(page.rows().map((row) => row[0]), ["<none>", "node:22-slim"]);
  assert.deepEqual(page.rows().map((row) => row[3]), ["Unused", "Base of 1 image"]);

  await page.show("volumes");
  assert.equal(page.rows().length, 3, "a list that is shown anew has All");
  await unused();
  assert.deepEqual(page.rows().map((row) => row[0]), ["eeee…eeeeee"]);

  await page.show("networks");
  assert.equal(valueIn(page.tab, binding(LIST, "containers-unused", "x-show")), false);
  assert.equal(page.rows().length, 3);

  // An engine gives them in another order at each read: the rows keep theirs.
  const names = page.rows().map((row) => row[0]);
  assert.deepEqual(names, names.toSorted());
  page.objects.networks.daemons[0].engines[0].networks.reverse();
  await page.lists.read("networks");
  assert.deepEqual(page.rows().map((row) => row[0]), names);
});

// `page.asks` holds the engine of each question about sizes, and `page.answer` answers the last one.
async function sizesPage(t) {
  const page = await objectsPage(t);
  page.asks = [];
  page.command = ({ verb, payload }) => {
    assert.equal(verb, "engine.volume.size");
    page.asks.push([payload.daemon, payload.engine]);
    return new Promise((done) => {
      page.answer = async (reply = fixture("engine.volume.size")) => {
        done(reply);
        await flush();
      };
    });
  };
  return page;
}

const measuring = (page) => valueIn(page.lists, binding(OBJECTS, "containers-measure", "x-show"));

test("the volumes show at once, and their sizes come by themselves, engine by engine", async (t) => {
  const page = await sizesPage(t);
  const sizes = () => page.sections().map((s) => s.rows.map((r) => r.cells.at(-1).text));
  await page.show("images");
  assert.deepEqual(page.asks, [], "only the volumes are measured");
  await page.show("volumes");
  const none = ["—", "—", "—"];
  assert.deepEqual(sizes(), [none, none]);
  assert.equal(measuring(page), true);
  assert.match(
    valueIn(page.lists, binding(OBJECTS, "containers-measure", "x-text")),
    /^Reading the sizes of WSL containers Linux/u,
  );
  await page.answer();
  await page.answer();
  const engine = "11111111-2222-4333-8444-555555555555";
  assert.deepEqual(page.asks, [
    ["01ARZ3NDEKTSV4RRFFQ69G5FAV", engine],
    ["01ARZ3NDEKTSV4RRFFQ69G5FB1", engine],
  ]);
  const measured = ["—", "296 MB", "1.3 GB"];
  assert.deepEqual(sizes(), [measured, measured]);
  assert.equal(measuring(page), false);
});

test("the sizes are read again after a Refresh, and not after a change", async (t) => {
  const page = await sizesPage(t);
  await page.show("volumes");
  await page.answer();
  await page.answer();
  await page.tab.load();
  await flush();
  await page.show("images");
  await page.show("volumes");
  assert.equal(page.asks.length, 2, "a change of the list, or its return, asks nothing");

  await page.tab.refresh();
  await flush();
  assert.equal(page.asks.length, 3);
  // A Refresh while the sizes are read: once more, when these are done.
  await page.tab.refresh();
  await flush();
  assert.equal(page.asks.length, 3);
  await page.answer();
  await page.answer();
  assert.equal(page.asks.length, 5);
  await page.answer();
  await page.answer();
  assert.deepEqual([page.asks.length, measuring(page)], [6, false], "and no more after that");
});

test("a measurement ends when the operator goes to another list or tab", async (t) => {
  for (const leave of [
    (page) => page.show("images"),
    (page) => {
      page.shell.state.$store.tabs.active = "consoles";
    },
  ]) {
    const page = await sizesPage(t);
    await page.show("volumes");
    await leave(page);
    await page.answer({ status: "error", reason: "no" });
    assert.equal(page.asks.length, 1, "the second engine is not asked");
    assert.deepEqual([valueIn(page.lists, "failures"), measuring(page)], [[], false]);

    // Back on the list it starts again: an error shows under the volumes, and the loop goes on.
    page.shell.state.$store.tabs.active = "containers";
    await page.show("volumes");
    await page.tab.load();
    await flush();
    await page.answer({ status: "error", reason: "no" });
    await page.answer();
    assert.deepEqual([page.asks.length, valueIn(page.lists, "failures").length], [3, 1]);
  }
});

test("a small volume has its bytes", async (t) => {
  const page = await objectsPage(t);
  const [, name] = listed(page.objects.volumes, "volumes").map((volume) => volume.name);
  for (const [size, text] of [[0, "0 B"], [1023, "1,023 B"], [1024, "1 KB"]]) {
    page.command = () => ({ status: "ok", sizes: [{ name, size }] });
    await page.show("volumes");
    await page.tab.refresh();
    await flush();
    const cells = page.sections()[0].rows.flatMap((r) => (r.id === name ? [r.cells.at(-1).text] : []));
    assert.deepEqual(cells, [text]);
  }
});

test("a slow list shows, whatever is asked while it is read", async (t) => {
  const page = await objectsPage(t);
  const images = page.objects.images;
  let arrive;
  page.objects.images = new Promise((done) => {
    arrive = () => done(images);
  });
  await page.show("images");
  for (let n = 0; n < 3; n += 1) {
    await page.tab.load();
    await flush();
  }
  assert.deepEqual(page.asked, ["images"], "one read at a time");
  // Another list does not wait for it.
  await page.show("volumes");
  assert.deepEqual([page.asked, page.rows().length], [["images", "volumes"], 3]);
  await page.show("images");
  arrive();
  await flush();
  assert.equal(page.rows().length, 5);
  assert.deepEqual(page.asked, ["images", "volumes", "images"], "one more read after it");
});

test("a list that is cut says so in its numbers", async (t) => {
  const page = await objectsPage(t);
  page.objects.images.daemons[0].engines[0].more = 50;
  await page.show("images");
  const seg = [valueIn(page.tab, "allObjectsLabel()"), valueIn(page.tab, "unusedLabel()")];
  assert.deepEqual(seg, ["All 60", "Unused 4 of 10 shown"]);
});

const listed = (reply, kind) => reply.daemons[0].engines[0][kind];

test("a measured size and an object detail name a row of their list", () => {
  const images = listed(fixture("api-containers--images"), "images");
  const volumes = listed(fixture("api-containers--volumes"), "volumes");
  const networks = listed(fixture("api-containers--networks"), "networks");

  assert.ok(volumes.every((volume) => volume.size === null), "a list measures no size");
  const names = volumes.map((volume) => volume.name);
  const { sizes } = fixture("engine.volume.size");
  assert.ok(sizes.length > 0);
  for (const one of sizes) assert.ok(names.includes(one.name), one.name);

  const { image } = fixture("api-containers-detail--image");
  assert.ok(images.some((row) => row.id === image.id), image.id);
  const { volume } = fixture("api-containers-detail--volume");
  assert.ok(names.includes(volume.name), volume.name);
  const { network } = fixture("api-containers-detail--network");
  assert.ok(networks.some((row) => row.id === network.id), network.id);
});
