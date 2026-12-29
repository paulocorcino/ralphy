// Unit tests for the Logs tab of the Containers detail pane (assets/ui/wb-containers-logs.ts and
// wb-containers-log-lines.ts): the `logs` level of the `containers` channel and the lines on the
// page. The bindings run from wb-containers-detail.part.html; the frames are the goldens
// `containers-log` and `containers-log-end`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";
import { union } from "./wb-containers-page.mjs";
import { channelsOf, closeChannel, commandBytes, onChannel, pageSockets } from "./wb-daemon-fixture.mjs";

const PANE = partMarkup("wb-containers-detail.part.html");
const SELECTED = { daemon: null, engine: "11111111-2222-4333-8444-555555555555", id: "a".repeat(64) };

// The value of `attr` on the first tag of the part whose class list has `cls`.
function binding(cls, attr) {
  const tag = PANE.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

const withLocals = (scope, locals) =>
  new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    has: (own, k) => k in own || k in scope,
    // A method that the markup calls writes its own component, not the added names.
    set: (_, k, v) => Reflect.set(scope, k, v),
  });

// The box of the lines, as far as the page draws into it.
function fakeBox() {
  const classes = new Set();
  const box = {
    children: [],
    classList: {
      contains: (cls) => classes.has(cls),
      toggle: (cls, on) => classes[on ? "add" : "delete"](cls),
    },
    scrollTop: 0,
    scrollHeight: 500,
    clientHeight: 100,
    replaceChildren: () => box.children.splice(0),
    append: (node) => {
      // Each line is 20 high.
      Object.defineProperty(node, "offsetTop", { configurable: true, get: () => box.children.indexOf(node) * 20 });
      node.remove = () => box.children.splice(box.children.indexOf(node), 1);
      box.children.push(node);
    },
    ownerDocument: {
      createElement: () => ({
        children: [],
        className: "",
        textContent: "",
        firstChild: null,
        classList: {
          toggle(cls, on) {
            this.on ??= new Set();
            this.on[on ? "add" : "delete"](cls);
          },
        },
        append(...nodes) {
          this.children.push(...nodes);
        },
      }),
    },
  };
  return box;
}

const textOf = (node) => node.children.at(-1).textContent;

// The Logs tab of a selected container on a page with a fake socket.
function logsPage() {
  const sockets = pageSockets();
  const loaded = loadComponent("wbContainersLogs", { window: fakeWindow() });
  const { scope: logs, window } = loaded;
  // A frame comes at once, until a test holds the frames.
  const frames = { held: null };
  window.requestAnimationFrame = (run) => (frames.held === null ? run() : frames.held.push(run));
  window.WBDaemon = sockets.d;
  // The page socket stays open while another user holds it, as presence does in the browser.
  sockets.withFakes(() => sockets.d.subscribeMachine("meter", () => {}));
  const box = fakeBox();
  // What the detail pane says to follow.
  const tail = (target = SELECTED, running = true) =>
    sockets.withFakes(() =>
      runIn(
        withLocals(logs, { $event: { detail: { target, running } } }),
        binding("containers-logs", "@workbench:containers-tail.window"),
      ),
    );
  tail();
  const ws = sockets.sockets[0];
  sockets.open(ws);
  const channel = () => channelsOf(ws, "containers").at(-1);
  const opens = () =>
    ws.sent.filter((f) => f.verb === "channel.open" && f.payload.kind === "containers").map((f) => f.payload);
  const closes = () => ws.sent.filter((f) => f.verb === "channel.close").map((f) => f.payload.channel);
  const send = (verb, payload) =>
    sockets.withFakes(() =>
      ws.onmessage({ data: onChannel(channel(), commandBytes({ id: 0, verb, payload })).buffer }),
    );
  const draw = () => {
    runIn(withLocals(logs, { $el: box }), binding("containers-log", "x-effect"));
    return box.children.map(textOf);
  };
  return { ...sockets, frames, logs, ws, box, tail, channel, opens, closes, send, draw };
}

const line = (text, stream = "stdout") => ({ stream, text });
// The frame of the lines `from` to `to`, the last one left out.
const batch = (from, to) => ({ lines: Array.from({ length: to - from }, (_, i) => line(`line ${from + i}`)) });

test("the error filter keeps the lines that report an error", () => {
  const page = logsPage();
  page.send("containers.log", fixture("containers-log"));
  page.send("containers.log", {
    lines: [
      line("GET /health 200"),
      line("FATAL: the disk is full"),
      line("thread main panicked"),
      line("java.lang.NullPointerException"),
      line("an Error came back"),
      line("plain words", "stderr"),
    ],
  });
  assert.equal(page.draw().length, 8);
  runIn(page.logs, binding("containers-logs-errors", "@click"));
  assert.deepEqual(page.draw(), [
    'ERROR: relation "carts" does not exist',
    "FATAL: the disk is full",
    "thread main panicked",
    "java.lang.NullPointerException",
    "an Error came back",
    "plain words",
  ]);
  assert.match(PANE, /x-show="errorsOnly"[^>]*>Errors: [^<]*stderr[^<]*panic/u, "the control says which lines");
  page.send("containers.log", { lines: [line("all good"), line("error again")] });
  assert.equal(page.draw().at(-1), "error again");
  assert.equal(page.draw().length, 7);
  runIn(page.logs, binding("containers-logs-all", "@click"));
  assert.equal(page.draw().length, 10);
});

test("the timestamp switch reads the log again", () => {
  const page = logsPage();
  const first = page.channel();
  assert.deepEqual(page.opens(), [
    { kind: "containers", channel: first, level: "logs", engine: SELECTED.engine, id: SELECTED.id, timestamps: false },
  ]);
  page.send("containers.log", { lines: [line("before")] });
  assert.deepEqual(page.draw(), ["before"]);
  page.withFakes(() => runIn(page.logs, binding("containers-logs-times", "@change")));
  assert.deepEqual(page.closes(), [first]);
  assert.equal(page.opens().at(-1).timestamps, true);
  assert.equal(valueIn(page.logs, binding("containers-logs-times", ":checked")), true);
  assert.deepEqual(page.draw(), [], "the lines with no time are gone");
  page.send("containers.log", fixture("containers-log"));
  page.draw();
  const [timed, plain] = page.box.children;
  assert.equal(timed.children.length, 2);
  assert.match(timed.children[0].textContent, /2026/u);
  assert.equal(plain.children.length, 1);
});

test("the log keeps its last 5000 lines", () => {
  const page = logsPage();
  page.send("containers.log", batch(0, 3000));
  assert.equal(page.draw().length, 3000);
  page.send("containers.log", batch(3000, 5010));
  const drawn = page.draw();
  assert.equal(drawn.length, 5000);
  assert.equal(drawn[0], "line 10");
  assert.equal(drawn.at(-1), "line 5009");
  assert.equal(valueIn(page.logs, binding("containers-logs-count", "x-text")), "5,000 lines");
});

test("the log keeps at most 8 MiB of text", () => {
  const page = logsPage();
  // 64 KiB in UTF-8, and half as many characters.
  const wide = "é".repeat(32 * 1024);
  const add = (text) => page.send("containers.log", { lines: [line(text)] });
  add(`${wide.slice(0, -1)}aa`);
  for (let i = 1; i < 128; i += 1) add(wide);
  assert.equal(page.draw().length, 128, "8 MiB is not too much");
  add("x");
  const drawn = page.draw();
  assert.equal(drawn.length, 128);
  assert.equal(drawn[0], wide, "the oldest line is gone");
  assert.equal(drawn.at(-1), "x");
});

test("each reason for the end of a log has its text", () => {
  const texts = {
    ended: "The container does not run: this is all its log.",
    "no-container": "This container was removed.",
    "no-engine": "This engine is no longer here.",
    "engine-lost": "The engine stopped answering.",
    off: "The containers view is off.",
  };
  const { reasons } = fixture("containers-log-end--words");
  assert.deepEqual(Object.keys(texts).toSorted(), reasons.toSorted());
  assert.deepEqual(union("LogEndReason").toSorted(), reasons.toSorted());
  for (const reason of reasons) {
    const page = logsPage();
    page.send("containers.log.end", { reason });
    assert.equal(valueIn(page.logs, binding("containers-logs-end", "x-text")), texts[reason], reason);
  }
});

test("a log channel closes with its tab", () => {
  const page = logsPage();
  const first = page.channel();
  // The pane says no log: its tab is Overview, or the Containers tab is not in front.
  page.tail(null);
  assert.deepEqual(page.closes(), [first]);
  page.tail();
  const second = page.channel();
  assert.notEqual(second, first);
  page.tail(null);
  assert.deepEqual(page.closes(), [first, second]);
});

test("a log that ended is read again only when the container runs again", () => {
  const page = logsPage();
  const first = page.channel();
  page.send("containers.log", { lines: [line("bye")] });
  page.send("containers.log.end", fixture("containers-log-end"));
  closeChannel(page, page.ws, first, "done");
  page.runRetries();
  assert.equal(page.opens().length, 1, "the log is not read a second time");
  assert.deepEqual(page.draw(), ["bye"]);
  page.tail(SELECTED, false);
  assert.equal(page.opens().length, 1);
  page.tail(SELECTED, true);
  assert.equal(page.opens().length, 2);
});

// The follow of `page` ends because the container did, and the container runs again.
const runAgain = (page) => {
  page.send("containers.log.end", fixture("containers-log-end"));
  page.tail(SELECTED, true);
};

const texts = (...all) => ({ lines: all.map((text) => line(text)) });

const scrollUp = (page) => {
  page.box.scrollTop = 100;
  runIn(withLocals(page.logs, { $el: page.box }), binding("containers-log", "@scroll"));
};

test("a container that restarts again and again is followed every 2 seconds at most", (t) => {
  let now = 0;
  t.mock.method(performance, "now", () => now);
  const page = logsPage();
  const waits = () => page.timers.filter(({ ms }) => ms > 0 && ms <= 2000);
  const fire = () => {
    page.withFakes(() => waits().at(-1).fn());
  };
  runAgain(page);
  assert.equal(page.opens().length, 2, "the first time at once");
  now = 500;
  runAgain(page);
  assert.equal(page.opens().length, 2);
  assert.deepEqual(waits().map(({ ms }) => ms), [1500]);
  now = 2000;
  fire();
  assert.equal(page.opens().length, 3);
  now = 5000;
  runAgain(page);
  assert.equal(page.opens().length, 4, "the last time is long ago");

  // The pane closes, or shows another container.
  for (const [other, opens] of [[null, 0], [{ ...SELECTED, id: "b".repeat(64) }, 1]]) {
    page.tail();
    runAgain(page);
    const before = page.opens().length;
    const waiting = waits().length;
    page.tail(other);
    now += 2000;
    fire();
    assert.equal(page.opens().length, before + opens, "no timer is left");
    page.tail(null);
    page.tail();
    runAgain(page);
    runAgain(page);
    assert.ok(waits().length > waiting, "a wait was there to end");
    page.tail(null);
  }
});

test("a log that is followed again does not move a reader who scrolled up", () => {
  const many = Array.from({ length: 600 }, () => "tick");
  const rows = [
    [["a", "b"], [["a", "b", "c"]], ["a", "b", "c"]],
    [["x", "x", "y"], [["x"], ["x", "y", "x"], ["z"]], ["x", "x", "y", "x", "z"]],
    [["a", "b"], [["c"]], ["a", "b", "c"]],
    [many, [many.slice(100), ["new"]], [...many, "new"]],
  ];
  for (const [known, frames, wanted] of rows) {
    const page = logsPage();
    page.send("containers.log", texts(...known));
    page.draw();
    scrollUp(page);
    runAgain(page);
    assert.equal(page.opens().length, 2);
    assert.deepEqual(page.draw(), known, "the lines stay");
    for (const frame of frames) page.send("containers.log", texts(...frame));
    assert.deepEqual(page.draw(), wanted);
    assert.equal(page.box.scrollTop, 100);
    assert.equal(valueIn(page.logs, binding("containers-logs-follow", ":checked")), false);
  }
});

test("the log follows its end until the operator scrolls up", () => {
  const page = logsPage();
  page.send("containers.log", { lines: [line("one")] });
  page.draw();
  assert.equal(page.box.scrollTop, 500);
  const scroll = (top) => {
    page.box.scrollTop = top;
    runIn(withLocals(page.logs, { $el: page.box }), binding("containers-log", "@scroll"));
  };
  scroll(100);
  assert.equal(valueIn(page.logs, binding("containers-logs-follow", ":checked")), false);
  page.send("containers.log", { lines: [line("two")] });
  page.draw();
  assert.equal(page.box.scrollTop, 100);
  scroll(400);
  assert.equal(valueIn(page.logs, binding("containers-logs-follow", ":checked")), true);
});

const press = (page, key, more = {}) =>
  runIn(
    withLocals(page.logs, { $event: { target: { value: "" }, ...more } }),
    binding("containers-logs-search", `@keydown.${key}.*?`),
  );

const searchFor = (page, value) =>
  runIn(withLocals(page.logs, { $event: { target: { value } } }), binding("containers-logs-search", "@input"));

const currentLine = (page) => {
  page.draw();
  return page.box.children.filter((node) => node.classList.on?.has("current")).map((node) => textOf(node));
};

const foundText = (page) => valueIn(page.logs, binding("containers-logs-found", "x-text"));

test("the search goes from match to match in the lines that show", () => {
  const page = logsPage();
  page.send("containers.log", texts("GET /a 200", "error (a.b)", "GET /b 200", "ERROR (A.B)", "error (axb)"));
  page.draw();
  searchFor(page, "(a.b)");
  const seen = () => [currentLine(page).join("|"), foundText(page)];
  assert.deepEqual(seen(), ["error (a.b)", "1 of 2"], "the text itself, in any case");
  assert.equal(page.box.scrollTop, 20 - 50, "the line is in the middle of the box");
  assert.equal(valueIn(page.logs, binding("containers-logs-follow", ":checked")), false);
  press(page, "enter");
  assert.deepEqual(seen(), ["ERROR (A.B)", "2 of 2"]);
  press(page, "enter");
  assert.deepEqual(seen(), ["error (a.b)", "1 of 2"], "past the end it starts again");
  press(page, "enter", { shiftKey: true });
  assert.deepEqual(seen(), ["ERROR (A.B)", "2 of 2"], "and before the start it goes to the end");
  page.send("containers.log", texts("error (a.b) again"));
  assert.deepEqual(seen(), ["ERROR (A.B)", "2 of 3"], "a new line does not move the reader");

  searchFor(page, "GET");
  assert.equal(foundText(page), "1 of 2");
  runIn(page.logs, binding("containers-logs-errors", "@click"));
  assert.deepEqual(seen(), ["", "No match"], "a line that does not show is no match");
  press(page, "escape");
  assert.deepEqual([valueIn(page.logs, "query"), foundText(page)], ["", ""]);

  searchFor(page, "error");
  page.tail({ ...SELECTED, id: "b".repeat(64) });
  assert.equal(valueIn(page.logs, "query"), "", "another container starts with no search");
});

test("Wrap is off at first, and a change keeps the reader at the same line", () => {
  const page = logsPage();
  page.send("containers.log", batch(0, 40));
  page.draw();
  const wraps = () => page.box.classList.contains("wrap");
  assert.equal(wraps(), false);
  scrollUp(page);
  page.box.scrollTop = 200;
  // With Wrap each line is 60 high.
  const toggle = page.box.classList.toggle;
  page.box.classList.toggle = (cls, on) => {
    toggle(cls, on);
    page.box.children.forEach((node, at) => {
      Object.defineProperty(node, "offsetTop", { value: at * 60 });
    });
  };
  runIn(page.logs, binding("containers-logs-wrap", "@change"));
  page.draw();
  assert.deepEqual([wraps(), page.box.scrollTop], [true, 600]);
});

test("the earlier lines come in one step, and the reader stays at the same line", () => {
  const page = logsPage();
  const offered = () => Boolean(valueIn(page.logs, binding("containers-logs-earlier", "x-show")));
  const load = () => page.withFakes(() => runIn(page.logs, binding("containers-logs-earlier", "@click")));
  page.send("containers.log", batch(4500, 4999));
  assert.equal(offered(), false, "a log of 499 lines has no earlier ones");
  page.send("containers.log", batch(4999, 5000));
  assert.equal(offered(), true);
  page.draw();
  scrollUp(page);
  const first = page.channel();
  load();
  assert.deepEqual(page.closes(), [first]);
  assert.equal(page.opens().at(-1).tail, 5000);
  assert.equal(valueIn(page.logs, binding("containers-logs-earlier", ":disabled")), true);
  page.send("containers.log", batch(0, 3000));
  assert.equal(page.draw().length, 500, "the old lines stay until all have come");
  page.send("containers.log", batch(3000, 5000));
  // The box is 90 000 higher once the lines are drawn.
  const append = page.box.append;
  page.box.append = (node) => {
    append(node);
    page.box.scrollHeight = 90_500;
  };
  const drawn = page.draw();
  assert.deepEqual([drawn.length, drawn[0], drawn.at(-1)], [5000, "line 0", "line 4999"]);
  assert.equal(page.box.scrollTop, 90_100);
  assert.equal(offered(), false);
  page.send("containers.log", batch(5000, 5001));
  assert.equal(page.draw().at(-1), "line 5000", "the log goes on");
});

test("the earlier lines of a short log show after a quiet time, or at its end", () => {
  for (const done of [
    (page) => page.withFakes(() => page.timers.findLast(({ ms }) => ms === 400).fn()),
    (page) => page.withFakes(() => page.timers.findLast(({ ms }) => ms === 3000).fn()),
    (page) => page.send("containers.log.end", fixture("containers-log-end")),
  ]) {
    const page = logsPage();
    page.send("containers.log", batch(100, 600));
    page.withFakes(() => runIn(page.logs, binding("containers-logs-earlier", "@click")));
    page.send("containers.log", batch(0, 600));
    assert.equal(page.draw().length, 500);
    done(page);
    assert.equal(page.draw().length, 600);
    assert.equal(valueIn(page.logs, "loading"), false);
  }
});

test("the lines of many batches are drawn once a frame", () => {
  const page = logsPage();
  page.frames.held = [];
  page.send("containers.log", texts("a"));
  page.send("containers.log", texts("b", "c"));
  assert.equal(page.frames.held.length, 1);
  assert.equal(valueIn(page.logs, "count"), 0);
  page.frames.held.pop()();
  assert.deepEqual(page.draw(), ["a", "b", "c"]);
  page.send("containers.log", texts("d"));
  assert.equal(page.frames.held.length, 1, "the next batch asks for its own frame");
});

test("a reader who scrolled up sees how many lines came, and goes to them", () => {
  const page = logsPage();
  const news = () => [
    Boolean(valueIn(page.logs, binding("containers-logs-news", "x-show"))),
    valueIn(page.logs, "newsText()"),
  ];
  page.send("containers.log", texts("a", "b"));
  page.draw();
  assert.equal(news()[0], false, "at the end nothing is new");
  scrollUp(page);
  assert.equal(news()[0], false);
  page.send("containers.log", texts("c"));
  assert.deepEqual(news(), [true, "1 new line"]);
  page.send("containers.log", texts("d", "error"));
  assert.deepEqual(news(), [true, "3 new lines"]);
  runIn(page.logs, binding("containers-logs-errors", "@click"));
  assert.deepEqual(news(), [true, "1 new line"], "only the lines that show");
  runIn(page.logs, binding("containers-logs-all", "@click"));

  runIn(page.logs, binding("containers-logs-news", "@click"));
  page.draw();
  assert.equal(page.box.scrollTop, 500);
  assert.deepEqual([news()[0], valueIn(page.logs, "following")], [false, true]);

  // The earlier lines are not new ones.
  page.send("containers.log", batch(100, 600));
  page.draw();
  scrollUp(page);
  page.withFakes(() => runIn(page.logs, binding("containers-logs-earlier", "@click")));
  page.send("containers.log", batch(0, 5000));
  assert.equal(page.draw().length, 5000);
  assert.equal(news()[0], false);
});
