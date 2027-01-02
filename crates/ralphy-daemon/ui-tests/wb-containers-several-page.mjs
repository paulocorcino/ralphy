// The ticks and the bar of the Containers tab on their page, for their tests. The bindings run from
// wb-containers.part.html, wb-containers-objects.part.html and wb-containers-several.part.html.
import assert from "node:assert/strict";
import { fixture, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";
import { LIST, OBJECTS, binding, listen, openPage, withLocals } from "./wb-containers-page.mjs";
import { buttonOf } from "./wb-containers-removal-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

export const BAR = partMarkup("wb-containers-several.part.html");
const attr = (tag, name) => tag.match(new RegExp(`\\s${name}="([^"]*)"`, "u"))[1];
export const hex = (n) => n.toString(16).padStart(64, "0");

// The bar on `page`, and the clicks on the boxes of its rows and groups. After each of them the
// effect of the list runs, as in the browser.
export function barOn(page, lists) {
  const magics = { $nextTick: (fn) => Promise.resolve().then(fn) };
  const ticks = page.shell.state.$store.containerTicks;
  const bar = loadComponent("wbContainersSeveral", { from: page.shell, magics }).scope;
  listen(page.window, BAR.split("containers-several")[0], bar);
  const [markup, root] = lists ? [OBJECTS, "containers-object-list"] : [LIST, "containers-list"];
  const offer = () => runIn(lists ?? page.tab, binding(markup, root, "x-effect"));
  offer();
  const groups = () =>
    lists
      ? valueIn(lists, "sections()").flatMap((s) => s.groups)
      : valueIn(page.tab, "hosts()").flatMap((h) => h.engines.flatMap((e) => e.groups));
  const rowOf = (name) => {
    const row = groups().flatMap((g) => g.rows).find((r) => r.name === name);
    assert.ok(row, `the list shows ${name}`);
    return row;
  };
  const box = markup.split("<").filter((tag) => tag.includes('class="containers-tick"'));
  const inRow = (name, what) => {
    const row = rowOf(name);
    return valueIn(withLocals(page.tab, { c: row, r: row }), attr(box[1], what));
  };
  const click = (name, shiftKey = false) => {
    const row = rowOf(name);
    assert.ok(row.tick, `${name} has a checkbox`);
    runIn(withLocals(page.tab, { c: row, r: row, $event: { shiftKey } }), attr(box[1], "@click"));
    offer();
  };
  // Click the box of the group `name`, and give what it shows then.
  const group = (name) => {
    const g = groups().find((one) => (one.name ?? one.label) === name);
    const $el = {};
    runIn(withLocals(page.tab, { g, $el }), attr(box[0], "@click"));
    offer();
    return $el;
  };
  // What the box of the group `name` shows after a change of its rows.
  const drawn = (name) => {
    const g = groups().find((one) => (one.name ?? one.label) === name);
    const $el = {};
    runIn(withLocals(page.tab, { g, $el }), attr(box[0], "x-effect"));
    return $el;
  };
  const press = async (cls, label) => {
    const a = valueIn(bar, "actions()").find((one) => one.label === label);
    runIn(withLocals(bar, { a, $el: buttonOf() }), binding(BAR, cls, "@click"));
    await flush();
  };
  const names = () => ticks.ticked().map((one) => one.name);
  const labels = () => valueIn(bar, "actions()").map((one) => one.label);
  const on = (cls, what) => valueIn(bar, binding(BAR, cls, what));
  return { bar, ticks, offer, rowOf, inRow, click, group, drawn, press, names, labels, on, groups };
}

// The page with `count` stopped containers more on its second engine: "test-1" and so on.
export async function manyPage(t, count) {
  const page = await openPage(t);
  const engine = page.list.daemons[0].engines[1];
  const [, stopped] = engine.containers;
  for (let n = 1; n <= count; n += 1) {
    engine.containers.push({ ...stopped, id: hex(n), name: `test-${n}` });
  }
  await page.tab.load();
  await flush();
  return { page, engine, ...barOn(page) };
}

export const removedOf = (number, kept) => ({ ...fixture("api-containers--removed"), number, kept });
