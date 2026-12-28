// Unit tests for the Containers switch of Settings (wb-containers-setting.ts), over the shared
// replies `api-containers` and `containers.enable`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, partMarkup, runIn, swapFetch } from "./harness.mjs";

const PART = partMarkup("wb-settings-dialog.part.html");
const SECTION = PART.slice(PART.indexOf('x-data="wbContainersSetting"')).split("</template>")[0];

test("the containers switch turns the view off", async (t) => {
  const sent = [];
  const replies = [fixture("api-containers"), fixture("containers.enable")];
  swapFetch(t, (url, init = {}) => {
    if (!/^\/api\/(containers|command)/u.test(String(url))) {
      return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
    }
    sent.push({ url: String(url), body: init.body });
    const body = replies.shift();
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
  });
  const { scope, window } = loadComponent("wbContainersSetting", { window: fakeWindow() });
  const states = [];
  window.addEventListener("workbench:containers-state", (e) => states.push(e.detail));
  await scope.load();
  assert.equal(sent[0].url, "/api/containers?local=1&only=state");
  assert.equal(scope.enabled, true, "the daemon's reading is on");

  const change = SECTION.match(/type="checkbox"[^>]*@change="([^"]*)"/u)[1];
  await runIn({ turn: (input) => scope.turn(input), $event: { target: { checked: false } } }, `return ${change}`);
  await new Promise((done) => {
    setImmediate(done);
  });

  assert.equal(sent[1].url, "/api/command");
  assert.deepEqual(JSON.parse(sent[1].body), { id: 1, verb: "containers.enable", payload: { enabled: false } });
  assert.equal(scope.enabled, false);
  assert.deepEqual(states, [{ on: true }, { on: false }]);
});
