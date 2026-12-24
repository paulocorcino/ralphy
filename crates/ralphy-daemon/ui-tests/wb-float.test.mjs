// Where a floating menu goes (wb-float.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { floatPlace } from "../assets/ui/wb-float.ts";

const MENU = { width: 264, height: 300 };

test("a menu opens under its button when it fits", () => {
  const at = floatPlace({ left: 300, bottom: 80 }, MENU, { width: 1400, height: 900 });
  assert.deepEqual(at, { left: 300, top: 84 });
});

test("a menu moves back to stay whole inside the page", () => {
  const at = floatPlace({ left: 350, bottom: 700 }, MENU, { width: 390, height: 844 });
  assert.deepEqual(at, { left: 118, top: 536 });
  const small = floatPlace({ left: 200, bottom: 100 }, MENU, { width: 240, height: 200 });
  assert.deepEqual(small, { left: 8, top: 8 }, "its first row stays in reach");
});
