// The zoom surface (wb-zoom-surface.ts) on a bare element: only pointer
// events, a size and a stage.
import { test } from "node:test";
import assert from "node:assert/strict";
import { attachZoomSurface } from "../assets/ui/wb-zoom-surface.ts";

function bare() {
  const listeners = {};
  const el = {
    clientWidth: 1000,
    clientHeight: 500,
    addEventListener: (type, fn) => {
      listeners[type] = fn;
    },
    getBoundingClientRect: () => ({ left: 0, top: 0 }),
  };
  return { el, listeners, stage: { style: {} } };
}

test("a wheel on a bare element changes the scale at the pointer", () => {
  const { el, listeners, stage } = bare();
  const ctl = attachZoomSurface(el, { stage, size: { w: 400, h: 200 }, cap: 1 }, () => {});
  ctl.fit();
  const before = stage.style.transform;
  let prevented = false;
  listeners.wheel({
    deltaY: -100,
    deltaMode: 0,
    ctrlKey: false,
    clientX: 300,
    clientY: 100,
    preventDefault: () => {
      prevented = true;
    },
  });
  assert.ok(prevented);
  assert.notEqual(stage.style.transform, before);
  const scale = Number(/scale\(([\d.]+)\)/u.exec(stage.style.transform)[1]);
  assert.ok(scale > 1, `scale ${scale}`);
});

test("the surface cancels the touch and gesture events Safari would zoom the page with", () => {
  const { el, listeners, stage } = bare();
  attachZoomSurface(el, { stage, size: { w: 400, h: 200 }, cap: 1 }, () => {});
  for (const type of ["touchmove", "touchend", "gesturestart", "gesturechange"]) {
    let prevented = false;
    listeners[type]({ preventDefault: () => (prevented = true) });
    assert.ok(prevented, type);
  }
});

test("many moves in one frame write the style once, with the last view", () => {
  const frames = [];
  globalThis.requestAnimationFrame = (fn) => frames.push(fn);
  try {
    const { el, stage } = bare();
    const ctl = attachZoomSurface(el, { stage, size: { w: 400, h: 200 }, cap: 1 }, () => {});
    ctl.zoom(2, { x: 0, y: 0 });
    ctl.zoom(2, { x: 0, y: 0 });
    assert.equal(frames.length, 1);
    assert.equal(stage.style.transform, undefined);
    frames[0]();
    assert.ok(stage.style.transform.endsWith(`scale(${ctl.scale()})`), stage.style.transform);
  } finally {
    delete globalThis.requestAnimationFrame;
  }
});
