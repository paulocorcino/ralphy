// The removal dialog of the Containers tab on its page, for the tests of the dialog. The bindings run
// from wb-containers-removal.part.html and from the panes that open it.
import assert from "node:assert/strict";
import { fixture, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";
import { PANE, binding, listen, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

export const PART = partMarkup("wb-containers-removal.part.html");
export const HEX = "a".repeat(64);
export const PARENT = "9".repeat(64);
export const NET = "7".repeat(64);
export const IMAGE = "1".repeat(64);
// A button at `bottom` of the page. `focused` counts how often it gets the focus.
export const anchorAt = (bottom) => {
  const anchor = { focused: 0, focus: () => (anchor.focused += 1), getBoundingClientRect: () => ({ top: bottom - 24, bottom, right: 300 }) };
  return anchor;
};
export const anchor = anchorAt(40);

// The removal component on `page`, hearing what its part hears.
export function dialogOn(page) {
  const focused = [];
  page.shell.state.$refs.removalCancel = { focus: () => focused.push("cancel") };
  page.shell.state.$refs.removalMenuItem = { focus: () => focused.push("menu") };
  const magics = { $nextTick: (fn) => Promise.resolve().then(fn), $refs: page.shell.state.$refs };
  const removal = loadComponent("wbContainersRemoval", { from: page.shell, magics }).scope;
  listen(page.window, PART.split('class="dropdown')[0], removal);
  const toasts = [];
  page.shell.state.$store.modals.toast = (text) => toasts.push(text);
  const sent = [];
  page.command = (command) => {
    sent.push(command);
    if (page.answer instanceof Error) throw page.answer;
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
  const summary = () => valueIn(removal, "summary()");
  const open = async (target) => {
    runIn(withLocals(removal, { target }), "openDialog(target)");
    await flush();
  };
  return { removal, sent, toasts, focused, on, click, confirmOff, rows, tick, summary, open };
}

// The page with the pane of the container shop-db-1, its "⋯" menu clicked, and the dialog.
export async function openOnContainer(t, plan) {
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

export const planned = (kind, id, name, more = {}) => ({ kind, id, name, offered: true, selected: false, ...more });

export function containerPlan(id) {
  return {
    state: "ready",
    items: [
      planned("container", id, "shop-db-1", { selected: true }),
      planned("network", NET, "shop_default", { offered: false, why: "used-by", used_by: ["shop-api-1"] }),
      planned("volume", HEX, HEX, { selected: true }),
      planned("volume", "b".repeat(64), "b".repeat(64), { selected: true, offered: false, why: "goes-with-container", goes_with: id }),
      planned("volume", "shop_data", "shop_data", { created: "2026-12-28T06:00:00Z" }),
      planned("volume", "shop", "shop", { offered: false, why: "used-by", used_by: ["a", "b", "c", "d"] }),
      planned("image", IMAGE, "app:1", { size: 2_000_000, tags: ["app:1", "app:latest"] }),
      planned("image", PARENT, "<none>", { offered: false, why: "goes-with-image", goes_with: IMAGE }),
    ],
  };
}


/** The target of a container that no list has. */
export const targetOf = (letter) => ({
  kind: "container",
  daemon: null,
  engine: "e1",
  id: letter.repeat(64),
  name: `web-${letter}`,
  place: "pc · Docker Linux",
});
