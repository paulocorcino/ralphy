// The removal dialog of the Containers tab (assets/ui/wb-containers-removal.ts) over the plans and
// the replies of the daemon, on the real markup of the part and of the panes that open it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";
import { LIST, OBJECT_PANE, PANE, binding, listen, objectsPage, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const PART = partMarkup("wb-containers-removal.part.html");
const HEX = "a".repeat(64);
const PARENT = "9".repeat(64);
const NET = "7".repeat(64);
const IMAGE = "1".repeat(64);
const anchor = { getBoundingClientRect: () => ({ bottom: 40, right: 300 }) };

// The removal component on `page`, hearing what its part hears.
function dialogOn(page) {
  const focused = [];
  page.shell.state.$refs.removalCancel = { focus: () => focused.push("cancel") };
  const magics = { $nextTick: (fn) => Promise.resolve().then(fn), $refs: page.shell.state.$refs };
  const removal = loadComponent("wbContainersRemoval", { from: page.shell, magics }).scope;
  listen(page.window, PART.split('class="dropdown')[0], removal);
  const toasts = [];
  page.shell.state.$store.modals.toast = (text) => toasts.push(text);
  const sent = [];
  page.command = (command) => {
    sent.push(command);
    return page.answer ?? { status: "ok", removed: [], kept: [], unknown: [] };
  };
  const on = (cls, attr) => valueIn(removal, binding(PART, cls, attr));
  const click = async (cls) => {
    runIn(removal, binding(PART, cls, "@click"));
    await flush();
  };
  const confirmOff = () => on("containers-removal-confirm", ":disabled");
  const rows = (name = "rows()") =>
    valueIn(removal, name).map((r) => `${r.ticked ? "[x]" : "[ ]"}${r.locked ? "!" : ""} ${r.label}${r.note && ` · ${r.note}`}`);
  const tick = (label) => {
    const row = [...valueIn(removal, "rows()"), ...valueIn(removal, "dataRows()")].find((r) => r.label === label);
    assert.ok(row && !row.locked, `there is a box to click at ${label}`);
    runIn(withLocals(removal, { row }), 'toggle(row)');
  };
  return { removal, sent, toasts, focused, on, click, confirmOff, rows, tick };
}

// The page with the pane of the container shop-db-1, its "⋯" menu clicked, and the dialog.
async function openOnContainer(t, plan) {
  const page = await openPage(t);
  await page.select("shop-db-1");
  const dialog = dialogOn(page);
  const { id } = fixture("api-containers-detail");
  page.plan = plan ?? containerPlan(id);
  const more = async () => {
    runIn(withLocals(page.pane, { $el: anchor }), binding(PANE, "containers-more", "@click.stop"));
    await flush();
    await dialog.click("containers-menu-remove");
  };
  return { page, id, more, ...dialog };
}

const planned = (kind, id, name, more = {}) => ({ kind, id, name, offered: true, selected: false, ...more });

function containerPlan(id) {
  return {
    state: "ready",
    items: [
      planned("container", id, "shop-db-1", { selected: true }),
      planned("network", NET, "shop_default", { offered: false, why: "used-by", used_by: ["shop-api-1"] }),
      planned("volume", HEX, HEX, { selected: true }),
      planned("volume", "b".repeat(64), "b".repeat(64), { selected: true, offered: false, why: "goes-with-container", goes_with: id }),
      planned("volume", "shop_data", "shop_data", { created: "2026-12-28T06:00:00Z" }),
      planned("volume", "shop", "shop", { offered: false, why: "named-alike", used_by: ["shop_data"] }),
      planned("image", IMAGE, "app:1", { size: 2_000_000, tags: ["app:1", "app:latest"] }),
      planned("image", PARENT, "<none>", { offered: false, why: "goes-with-image", goes_with: IMAGE }),
    ],
  };
}

test("the removal dialog names what goes", async (t) => {
  const d = await openOnContainer(t);
  d.page.plan = new Promise((done) => {
    d.arrive = done;
  });
  await d.more();
  assert.equal(valueIn(d.removal, "removalOpen"), true);
  assert.equal(d.confirmOff(), true, "no Remove before the plan is there");
  assert.deepEqual(d.focused, ["cancel"], "Enter on the focused button removes nothing");
  d.arrive(containerPlan(d.id));
  await flush();
  assert.equal(d.confirmOff(), false);
  assert.deepEqual(d.rows(), [
    "[x]! Container shop-db-1",
    "[ ]! Network shop_default · used by shop-api-1",
    "[x] Volume aaaa…aaaaaa",
    "[x]! Volume bbbb…bbbbbb · goes with the container",
    "[ ] Image app:1, app:latest · 2 MB · no other container uses it",
    "[ ]! Image <none> 999999999999 · goes with the image",
  ]);
  assert.deepEqual(d.rows("dataRows()"), ["[ ] Volume shop_data", "[ ]! Volume shop · shop_data has a similar name"], "a named volume is apart and not ticked");
  assert.equal(valueIn(d.removal, "severalFolders"), false);
  const summary = () => valueIn(d.removal, "summary()");
  assert.equal(summary(), "container shop-db-1, 2 anonymous volumes.");
  d.tick("Image app:1, app:latest");
  d.tick("Volume shop_data");
  assert.equal(summary(), "container shop-db-1, 2 anonymous volumes, volume shop_data, image app:1, app:latest, image <none> 999999999999.");
  assert.equal(d.page.planned.length, 1, "the dialog works from the plan it showed");
});

test("a removal sends only the ticked items", async (t) => {
  const d = await openOnContainer(t);
  await d.more();
  d.tick("Volume aaaa…aaaaaa");
  d.tick("Image app:1, app:latest");
  d.tick("Volume shop_data");
  await d.click("containers-removal-confirm");
  const { daemon, engine } = fixture("api-containers-detail");
  assert.deepEqual(d.sent.map(({ verb, payload }) => ({ verb, payload })), [
    {
      verb: "engine.container.remove",
      payload: {
        daemon,
        engine,
        target: d.id,
        items: [
          { kind: "container", id: d.id },
          { kind: "volume", id: "b".repeat(64) },
          { kind: "volume", id: "shop_data", created: "2026-12-28T06:00:00Z" },
          { kind: "image", id: IMAGE, tags: ["app:1", "app:latest"] },
          { kind: "image", id: PARENT },
        ],
      },
    },
  ]);
  assert.equal(valueIn(d.removal, "removalOpen"), false, "all gone closes the dialog");
});

test("a second click sends nothing, and closing does not stop the removal", async (t) => {
  const d = await openOnContainer(t);
  await d.more();
  d.page.answer = new Promise((done) => {
    d.answered = done;
  });
  await d.click("containers-removal-confirm");
  await d.click("containers-removal-confirm");
  assert.equal(d.sent.length, 1);
  assert.equal(d.confirmOff(), true);
  assert.equal(valueIn(d.removal, "footNote()"), "Closing does not stop the removal.");
  await d.click("containers-removal-cancel");
  assert.equal(valueIn(d.removal, "removalOpen"), false);
  await d.more();
  assert.deepEqual([valueIn(d.removal, "running"), d.page.planned.length], [true, 1], "the same removal shows again");
  await d.click("containers-removal-cancel");
  d.answered(fixture("engine.container.remove"));
  await flush();
  assert.equal(d.toasts.length, 1);
  assert.match(d.toasts[0], /was kept: it changed\./u);
});

test("what stays shows why, and what is unknown may be gone", async (t) => {
  const d = await openOnContainer(t);
  await d.more();
  d.page.answer = {
    status: "ok",
    removed: [{ kind: "volume", id: HEX }],
    kept: [{ kind: "container", id: d.id, why: "refused", stopped: true, engine_text: "no" }],
    unknown: [{ kind: "image", id: IMAGE, tags_gone: ["app:1"] }, { kind: "container", id: "d".repeat(64), stopped: true }],
  };
  await d.click("containers-removal-confirm");
  assert.equal(valueIn(d.removal, "removalOpen"), true);
  assert.equal(valueIn(d.removal, "gone()"), "Removed: Volume aaaa…aaaaaa.");
  assert.deepEqual(valueIn(d.removal, "kept()").map((k) => [k.text, k.engineText]), [
    ["Container shop-db-1 was kept: the engine refused it. It is stopped now.", "no"],
  ]);
  assert.deepEqual(valueIn(d.removal, "unknown()"), [
    "Image app:1, app:latest may be gone. Tags removed: app:1.",
    "container dddddddddddd may be gone. It is stopped now.",
  ]);
  assert.equal(valueIn(d.removal, "confirmShown()"), false, "a new confirmation needs a new plan");
});

test("a project is removed from its row", async (t) => {
  const page = await openPage(t);
  const d = dialogOn(page);
  const ids = ["c", "d"].map((c) => c.repeat(64));
  page.plan = {
    state: "ready",
    several_folders: true,
    items: [
      planned("container", ids[0], "shop-api-1", { selected: true }),
      planned("container", ids[1], "shop-db-1", { selected: true }),
      planned("network", NET, "shop_default", { selected: true }),
    ],
  };
  const [{ h, e, g }] = valueIn(page.tab, "hosts()").flatMap((host) =>
    host.engines.flatMap((engine) =>
      engine.groups.filter((one) => one.compose).map((one) => ({ h: host, e: engine, g: one })),
    ),
  );
  runIn(withLocals(page.tab, { h, e, g, $el: anchor }), binding(LIST, "container-group-more", "@click.stop"));
  assert.equal(valueIn(d.removal, "menu.label"), "Remove project…");
  await d.click("containers-menu-remove");
  assert.equal(valueIn(d.removal, "title()"), `Remove project ${g.name}`);
  assert.equal(valueIn(d.removal, binding(PART, "containers-removal-folders", "x-show")), true);
  assert.match(page.planned.at(-1), new RegExp(`id=${g.name}&target=project$`, "u"));
  assert.equal(valueIn(d.removal, "summary()"), "2 containers, 1 network.");
  await d.click("containers-removal-confirm");
  const [{ verb, payload }] = d.sent;
  assert.deepEqual([verb, payload.target, payload.items.length], ["engine.compose.remove", g.name, 3]);
});

// The pane of the image `name` in the Images list.
async function imagePane(t, reply) {
  const page = await objectsPage(t);
  page.detail = reply;
  await page.show("images");
  await page.choose(page.rows()[0][0]);
  const on = (cls, attr) => valueIn(page.paned, binding(OBJECT_PANE, cls, attr));
  return { ...dialogOn(page), page, on };
}

test("an image in use offers no removal", async (t) => {
  const used = fixture("api-containers-detail--image");
  const busy = await imagePane(t, used);
  assert.equal(busy.on("containers-remove-image", ":disabled"), true);
  assert.equal(busy.on("containers-remove-image", ":title"), "Used by shop-api-1");
  runIn(busy.page.paned, binding(OBJECT_PANE, "containers-remove-image", "@click"));
  await flush();
  assert.equal(valueIn(busy.removal, "removalOpen"), false);

  // The control: an image that nothing uses opens the dialog of its plan.
  const free = await imagePane(t, { ...used, image: { ...used.image, containers: [] } });
  assert.equal(free.on("containers-remove-image", ":disabled"), false);
  runIn(free.page.paned, binding(OBJECT_PANE, "containers-remove-image", "@click"));
  await flush();
  assert.equal(valueIn(free.removal, "removalOpen"), true);
  assert.match(free.page.planned.at(-1), /target=image$/u);
});

const key = ({ kind, id }) => `${kind} ${id}`;

test("what a plan selects is offered, and a named volume is not selected", () => {
  const plan = fixture("api-containers-removal");
  assert.equal(plan.state, "ready");
  const selected = plan.items.filter((entry) => entry.selected);
  assert.ok(selected.every((entry) => entry.offered));
  assert.deepEqual(selected.map((entry) => key(entry)), [`container ${"c".repeat(64)}`, `volume ${"a".repeat(64)}`]);
  const [image] = plan.items.filter((entry) => entry.kind === "image");
  assert.deepEqual(image.tags, ["app:1"], "the verb gets the tags back");
});

test("a removal names each item once: gone, kept with why, or unknown", () => {
  const replies = {
    container: fixture("engine.container.remove"),
    project: fixture("engine.compose.remove"),
    image: fixture("engine.image.remove"),
  };
  for (const [target, { status, removed, kept, unknown }] of Object.entries(replies)) {
    assert.equal(status, "ok");
    const named = [...removed, ...kept, ...unknown].map((entry) => key(entry));
    assert.equal(new Set(named).size, named.length, target);
    assert.ok(kept.every((entry) => typeof entry.why === "string"), target);
  }
  assert.deepEqual(replies.container.kept.map((entry) => entry.why), ["changed"]);
});
