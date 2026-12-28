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

test("Measure sizes fills the sizes of each engine", async (t) => {
  const page = await objectsPage(t, "volumes");
  const sizes = () => page.sections().map((s) => s.rows.map((r) => r.cells.at(-1).text));
  const none = ["—", "—", "—"];
  const sent = [];
  let answer;
  page.command = ({ verb, payload }) => {
    sent.push([verb, payload.daemon, payload.engine]);
    return new Promise((done) => {
      answer = () => done(fixture("engine.volume.size"));
    });
  };
  await page.tab.load();
  await flush();
  assert.deepEqual(sizes(), [none, none]);
  assert.deepEqual(sent, [], "a list measures nothing");

  runIn(page.lists, binding(OBJECTS, "containers-measure-sizes", "@click"));
  await flush();
  const note = () => valueIn(page.lists, binding(OBJECTS, "containers-measure-note", "x-text"));
  assert.match(note(), /^Reading the sizes of WSL containers Linux/u);
  answer();
  await flush();
  answer();
  await flush();

  const engine = "11111111-2222-4333-8444-555555555555";
  assert.deepEqual(sent, [
    ["engine.volume.size", "01ARZ3NDEKTSV4RRFFQ69G5FAV", engine],
    ["engine.volume.size", "01ARZ3NDEKTSV4RRFFQ69G5FB1", engine],
  ]);
  const measured = ["—", "296 MB", "1.3 GB"];
  assert.deepEqual(sizes(), [measured, measured]);
  assert.equal(note(), "Sizes take a few seconds to read.");
});

test("Measure sizes ends when the operator goes to another list or tab", async (t) => {
  const { sizes: read } = fixture("engine.volume.size");
  for (const leave of [
    (page) => page.show("images"),
    (page) => {
      page.shell.state.$store.tabs.active = "consoles";
    },
  ]) {
    const page = await objectsPage(t, "volumes");
    let asked = 0;
    let answer;
    page.command = () => {
      asked += 1;
      return new Promise((done) => {
        answer = done;
      });
    };
    runIn(page.lists, binding(OBJECTS, "containers-measure-sizes", "@click"));
    await flush();
    await leave(page);
    answer({ status: "error", reason: "no" });
    await flush();
    assert.equal(asked, 1, "the second engine is not asked");
    assert.deepEqual([valueIn(page.lists, "failures"), valueIn(page.lists, "isMeasuring()")], [[], false]);

    // The control: an error shows under the volumes, and the loop goes on.
    page.shell.state.$store.tabs.active = "containers";
    await page.show("volumes");
    runIn(page.lists, binding(OBJECTS, "containers-measure-sizes", "@click"));
    await flush();
    answer({ status: "error", reason: "no" });
    await flush();
    answer({ status: "ok", sizes: read });
    await flush();
    assert.deepEqual([asked, valueIn(page.lists, "failures").length], [3, 1]);
  }
});

test("a small volume has its bytes", async (t) => {
  const page = await objectsPage(t, "volumes");
  const [, name] = listed(page.objects.volumes, "volumes").map((volume) => volume.name);
  for (const [size, text] of [[0, "0 B"], [1023, "1,023 B"], [1024, "1 KB"]]) {
    page.command = () => ({ status: "ok", sizes: [{ name, size }] });
    runIn(page.lists, binding(OBJECTS, "containers-measure-sizes", "@click"));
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
