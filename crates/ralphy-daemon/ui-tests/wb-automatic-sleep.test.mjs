// Unit tests for Settings → Automatic sleep (wb-automatic-sleep.ts), over the shared replies
// `consoles.automatic-sleep` and `consoles.automatic-sleep.status`, and for its words.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bindingNames, fixture, loadComponent, partMarkup, swapFetch } from "./harness.mjs";
import { automaticSleepText, timeText } from "../assets/ui/wb-automatic-sleep.ts";

const STATUS = fixture("consoles.automatic-sleep.status");

// The section, loaded, with a daemon that answers each command with the next reply.
async function openSection(t, ...replies) {
  const sent = [];
  swapFetch(t, (url, init = {}) => {
    if (url !== "/api/command") return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
    const { verb, payload } = JSON.parse(init.body);
    sent.push([verb, payload]);
    const body = replies.shift();
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
  });
  const { scope } = loadComponent("wbAutomaticSleep");
  await scope.load();
  return { s: scope, sent };
}

test("the section shows the daemon's setting and sends each change", async (t) => {
  const { s, sent } = await openSection(t, STATUS, fixture("consoles.automatic-sleep"));
  assert.deepEqual([s.loaded, s.on, s.minutes], [true, false, 60]);
  s.on = true;
  await s.setMinutes({ valueAsNumber: 90 });
  assert.deepEqual(sent, [
    ["consoles.automatic-sleep.status", {}],
    ["consoles.automatic-sleep", { on: true, minutes: 90 }],
  ]);
  assert.deepEqual([s.on, s.minutes, s.note], [true, 90, ""]);
});

test("a refused change puts the control back and says why", async (t) => {
  const refused = { status: "error", message: "it could not be saved. The daemon log has the cause." };
  const { s } = await openSection(t, STATUS, refused, refused);
  const box = { checked: true };
  await s.turn(box);
  assert.deepEqual([box.checked, s.on], [false, false]);
  assert.equal(
    s.note,
    "Could not change the automatic sleep: it could not be saved. The daemon log has the cause.",
  );
  const field = { valueAsNumber: 5, value: "5" };
  await s.setMinutes(field);
  assert.equal(field.value, "60");
});

test("the words say when a console sleeps, or what holds it", () => {
  const now = 1_000_000;
  assert.equal(automaticSleepText(undefined, now), "");
  assert.equal(automaticSleepText({ at: 900 }, now), "Sleeps by itself in 1 min", "the time passed");
  const texts = fixture("consoles.automatic-sleep.status--plans").plans.map((plan) => automaticSleepText(plan, now));
  assert.equal(texts[0], "Sleeps by itself in 12 min");
  assert.equal(texts[1], "Stays awake: Always on is on");
  assert.ok(texts.every((text) => !text.includes("undefined")), "each plan of the daemon has words");
  assert.deepEqual([90, 120, 150].map((m) => timeText(m)), ["90 min", "2 h", "2 h 30 min"]);
});

// pin: the markup reads only names its component can see.
test("every name the section's markup reads is its own", () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const from = part.indexOf('x-data="wbAutomaticSleep"');
  const own = part.slice(from, part.indexOf("</template>", from));
  // The row "Idle agents now" has its own component.
  const section = own.replace(/<div class="set-row idle-agents"[\s\S]*?<\/div>\s*<p[\s\S]*?<\/div>/u, "");
  const { scope } = loadComponent("wbAutomaticSleep");
  const names = [...section.matchAll(/\s(?:x-(?!data)[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)]
    .flatMap(([, value]) => bindingNames(value))
    .filter((name) => !name.startsWith("$"));
  assert.ok(names.length > 5, "the section has bindings");
  for (const name of names) assert.ok(name in scope, `${name} is not in wbAutomaticSleep`);
});
