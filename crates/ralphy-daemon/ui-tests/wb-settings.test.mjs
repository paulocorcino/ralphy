// The settings schema in `wb-settings.ts` and the way index.html renders it.
// The dialog's code (`saveSetting` and the rest) is tested in
// wb-settings-dialog.test.mjs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { assembledPage, loadComponent, withoutComments } from "./harness.mjs";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

// pin: a password field renders only while its own modal is open —
// the gate is an x-if of the markup, and node runs no Alpine over it.
// A password field is kept out of the DOM while its modal is closed (the
// browser's password manager pairs any `type="password"` in the document with
// the next text field typed into). The gate must be the flag of the modal the
// field sits in: gated on another modal's flag, the field never renders at all.
test("each modal's password fields render when THAT modal is open", () => {
  // The whole page with its parts put in, so every modal is walked. Comments
  // dropped first: their prose quotes tags like `<div>`.
  const html = withoutComments(assembledPage("index.html"));
  // The scrim's body runs to the `</div>` that closes it, found by depth.
  const scrimBody = (start) => {
    let depth = 0;
    for (const t of html.slice(start).matchAll(/<div[\s>]|<\/div>/gu)) {
      depth += t[0] === "</div>" ? -1 : 1;
      if (depth === 0) return html.slice(start, start + t.index);
    }
    throw new Error(`the modal scrim at offset ${start} is never closed`);
  };
  let checked = 0;
  for (const m of html.matchAll(/<div class="modal-scrim" x-cloak x-bind="\$store\.modals\.scrim\('([^']+)'/gu)) {
    const flag = m[1];
    const body = scrimBody(m.index);
    for (const g of body.matchAll(/<template x-if="([^"]+)">\s*<input[^>]*type="password"/gu)) {
      checked += 1;
      assert.ok(
        g[1].split("&&").map((t) => t.trim()).includes(flag),
        `a password field in the modal shown by \`${flag}\` is gated by \`${g[1]}\``,
      );
    }
  }
  assert.ok(checked >= 4, `expected the Settings and Security password fields, checked ${checked}`);
});

// pin: the read-only toggle is disabled —
// the :disabled binding is only in the markup, and node runs no Alpine over it.
// The daemon refuses to write `queue.trust_all_comments` from a browser, so the
// row declares it read-only and the toggle that renders it is disabled: a
// checkbox that takes a click and answers "refused" is the failure.
test("the read-every-comment toggle is read-only and rendered disabled", () => {
  const item = WB_SETTINGS.flatMap((s) => s.items).find(
    (it) => it.key === "queue.trust_all_comments",
  );
  assert.equal(item.type, "toggle");
  assert.equal(item.readonly, true);
  assert.match(item.help, /ralphy config set queue\.trust_all_comments true/u);
  const html = withoutComments(assembledPage("index.html"));
  const toggle = html.match(/<template x-if="it\.type === 'toggle'">\s*<input[^>]*>/u);
  assert.ok(toggle, "the toggle template is gone");
  assert.match(toggle[0], /:disabled="fieldDisabled\(sec, it\)"/u);
  const { scope } = loadComponent("wbSettingsDialog");
  assert.equal(scope.fieldDisabled({ scope: "client" }, item), true);
  assert.equal(scope.fieldDisabled({ scope: "client" }, { ...item, readonly: false }), false);
});

// The daemon lets a browser set the console workflow key, so the Antigravity
// section offers it as a toggle the operator can change, off by default.
test("the Antigravity section offers the console workflow toggle, editable and off", () => {
  const section = WB_SETTINGS.find((s) => s.id === "antigravity");
  assert.ok(section, "there is no Antigravity section");
  assert.equal(section.title, "Antigravity");
  assert.equal(section.scope, "project");
  const item = section.items.find(
    (it) => it.key === "antigravity.console_agent_workflow_i_understand_the_risk",
  );
  assert.ok(item, "the section does not offer the console workflow key");
  assert.equal(item.type, "toggle");
  assert.equal(item.default, false);
  assert.notEqual(item.readonly, true);
});
