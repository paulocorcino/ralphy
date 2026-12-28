// The rules for markdown from outside. What the real sanitizer keeps under them is checked in
// three browsers by tests/browser/security/wb_markdown_rules.py.
import assert from "node:assert/strict";
import { test } from "node:test";
import { loadComponent } from "./harness.mjs";

test("markdown: every place that draws it forbids CSS, forms and buttons", () => {
  const saved = { marked: globalThis.marked, DOMPurify: globalThis.DOMPurify };
  const configs = [];
  globalThis.marked = { parse: (text) => text };
  globalThis.DOMPurify = {
    sanitize(html, config) {
      configs.push(config);
      return html;
    },
  };
  try {
    loadComponent("wbBoard").scope.renderIssueMd("text");
    const planMd = "<!-- ralphy-plan: issue=42 -->\n## Summary\ntext\n";
    const { scope } = loadComponent("wbRuns");
    scope.planProseIsCurrent = () => true;
    scope.renderPlanSection({ active: 42, planMd }, "Summary");
  } finally {
    globalThis.marked = saved.marked;
    globalThis.DOMPurify = saved.DOMPurify;
  }
  assert.equal(configs.length, 2);
  for (const config of configs) {
    assert.deepEqual(config?.FORBID_ATTR, ["style"]);
    for (const tag of ["style", "form", "button"]) assert.ok(config.FORBID_TAGS.includes(tag), tag);
    assert.ok(!config.FORBID_TAGS.includes("input"), "a task list keeps its boxes");
  }
});
