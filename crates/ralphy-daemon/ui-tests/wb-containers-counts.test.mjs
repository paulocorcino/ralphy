// The reader of the counts of the Containers tab (assets/ui/wb-containers-counts.ts): when it
// reads, and which number of an engine it keeps. The replies are the goldens of the daemon.
import { test } from "node:test";
import assert from "node:assert/strict";
import { countsReader } from "../assets/ui/wb-containers-counts.ts";
import { fixture, swapFetch } from "./harness.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

// A reader whose reads wait for `answer`, and what it told last.
function reader(t) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const made = { reads: [], told: null };
  swapFetch(t, (url) => new Promise((done) => {
    const body = fixture("api-containers--counts");
    made.reads.push({ url: String(url), done: () => done({ ok: true, status: 200, json: () => Promise.resolve(body) }) });
  }));
  const counts = countsReader();
  const hold = () => counts.hold((numbers) => {
    made.told = numbers;
  });
  const answer = async () => {
    made.reads.at(-1).done();
    await flush();
  };
  return Object.assign(made, { counts, hold, answer });
}

const numbers = (told) => Object.values(told);
const ALL = { images: 5, volumes: 3, networks: 3 };

test("the counts are read one at a time, at most once every 5 s", async (t) => {
  const made = reader(t);
  made.hold();
  made.counts.ask();
  assert.deepEqual(made.reads.map((read) => read.url), ["/api/containers?kind=counts"]);

  // Changes during a read lead to one more at its end.
  made.counts.ask();
  made.counts.ask();
  t.mock.timers.tick(5000);
  assert.equal(made.reads.length, 1, "one read at a time");
  await made.answer();
  assert.equal(made.reads.length, 2);
  assert.deepEqual(numbers(made.told), [ALL, ALL]);
  await made.answer();

  // The next one waits for the rest of the 5 s.
  made.counts.ask();
  t.mock.timers.tick(4999);
  assert.equal(made.reads.length, 2);
  t.mock.timers.tick(1);
  assert.equal(made.reads.length, 3);
  await made.answer();
  t.mock.timers.tick(60000);
  assert.equal(made.reads.length, 3, "no change, no read");
});

test("a view that is not shown reads no counts", async (t) => {
  const made = reader(t);
  made.counts.ask();
  assert.equal(made.reads.length, 0);

  made.hold();
  made.counts.ask();
  made.counts.ask();
  made.counts.drop();
  await made.answer();
  t.mock.timers.tick(60000);
  assert.equal(made.reads.length, 1);
  assert.equal(made.told, null, "a reply that comes late is left out");

  // No pause is left from before: the view that opens reads at once.
  made.hold();
  made.counts.ask();
  made.counts.drop();
  made.hold();
  await made.answer();
  made.counts.ask();
  assert.equal(made.reads.length, 3);
});

test("a list that was just read gives the newest number", async (t) => {
  const made = reader(t);
  made.hold();
  made.counts.ask();
  const images = fixture("api-containers--images");
  const listed = images.daemons[0].engines[0].images.length - 1;
  images.daemons[0].engines[0].images.length = listed;

  made.counts.listRead("images", images.daemons);
  await made.answer();
  assert.deepEqual(numbers(made.told)[0], { ...ALL, images: listed });

  // A read of the counts that begins after the list is newer.
  made.counts.ask();
  t.mock.timers.tick(5000);
  await made.answer();
  assert.deepEqual(numbers(made.told)[0], ALL);
});

test("an engine that is lost loses its numbers", async (t) => {
  const made = reader(t);
  made.hold();
  made.counts.ask();
  await made.answer();
  const { daemons } = fixture("api-containers--objects");
  made.counts.containersRead(daemons);
  assert.equal(numbers(made.told).length, 2);

  daemons[1].engines[0].state = "stopped";
  made.counts.containersRead(daemons);
  assert.deepEqual(numbers(made.told), [ALL]);
});
