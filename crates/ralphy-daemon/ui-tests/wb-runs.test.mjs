// Unit tests for assets/ui/wb-runs.ts — the run-snapshot mapper and the step
// vocabulary (#330), against the real module with no DOM. Lives OUTSIDE
// assets/ui on purpose: lib.rs embeds all of assets/ui via include_dir!.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { WBRun } from "../assets/ui/wb-runs.ts";
import { clockTime } from "../assets/ui/wb-time.ts";

test("fromSnapshot maps the plan block to steps and the issue it belongs to", () => {
  const run = WBRun.fromSnapshot({
    runid: "01X",
    plan: { issue: 72, steps: [{ text: "a", status: "noticed" }, { text: "b", status: "checked" }] },
  });
  assert.equal(run.steps[0].status, "noticed");
  assert.equal(run.steps[0].text, "a");
  assert.equal(run.steps[1].status, "checked");
  assert.equal(run.planIssue, 72);
  assert.equal(run.planReadFailed, false);
});

test("a document with no plan key yields no steps and no plan issue", () => {
  const run = WBRun.fromSnapshot({ runid: "01X" });
  assert.deepEqual(run.steps, []);
  assert.equal(run.planIssue, null);
});

test("a queue total of 0 stays 0, and an absent total is the issue count", () => {
  const issues = [{ number: 1, status: "pending" }, { number: 2, status: "pending" }];
  assert.equal(WBRun.fromSnapshot({ runid: "01X", queue: { total: 0 }, issues }).queueTotal, 0);
  assert.equal(WBRun.fromSnapshot({ runid: "01X", queue: { total: 5 }, issues }).queueTotal, 5);
  assert.equal(WBRun.fromSnapshot({ runid: "01X", issues }).queueTotal, 2);
});

// --- what is running, and for how long --------------------------------------
// The picker used to print the VENDOR ("codex"), which does not say which model
// is burning quota. The document has carried model/effort/budget per issue since
// the fold's Planning/Executing arms; the mapper was dropping them.
const RUNNING = {
  runid: "01X",
  exec_agent: "codex",
  started_at: "2026-07-29T09:00:00-03:00",
  phase: { active: 350, state: "executing", since: "2026-07-29T10:00:00-03:00" },
  issues: [
    { number: 350, title: "a", status: "executing", model: "gpt-5.6-sol", effort: "medium", budget_min: 45 },
    { number: 351, title: "b", status: "pending" },
  ],
};

test("fromSnapshot carries the render facts the picker names", () => {
  const run = WBRun.fromSnapshot(RUNNING);
  assert.equal(run.issues[0].model, "gpt-5.6-sol");
  assert.equal(run.issues[0].effort, "medium");
  assert.equal(run.issues[0].budgetMin, 45);
  assert.equal(run.since, "2026-07-29T10:00:00-03:00");
  assert.equal(run.startedAt, "2026-07-29T09:00:00-03:00");
  // A queued issue genuinely has no model yet — absent, not zero.
  assert.equal(run.issues[1].model, null);
  assert.equal(run.issues[1].budgetMin, null);
});

test("modelEffort mirrors the CLI's `model / effort` segment", () => {
  const wb = WBRun;
  assert.equal(wb.modelEffort("gpt-5.6-sol", "medium"), "gpt-5.6-sol / medium");
  assert.equal(wb.modelEffort("opus", null), "opus");
  assert.equal(wb.modelEffort("", "high"), "", "no model, no segment — the effort alone names nothing");
  assert.equal(wb.modelEffort(null, null), "");
});

test("runTitle names the model and falls back to the vendor, never inventing one", () => {
  const wb = WBRun;
  const run = wb.fromSnapshot(RUNNING);
  assert.equal(wb.runTitle(run), "gpt-5.6-sol / medium");
  assert.equal(wb.runIdentity(run), "codex · executing #350");

  // Before the first phase event, and on an issue that carries no model: the
  // vendor is a true statement where the model is simply not known yet.
  const starting = wb.fromSnapshot({ runid: "01Y", exec_agent: "kimi", issues: RUNNING.issues });
  assert.equal(wb.runTitle(starting), "kimi");
  const queued = wb.fromSnapshot({ ...RUNNING, phase: { active: 351, state: "planning" } });
  assert.equal(wb.runTitle(queued), "codex");
  assert.equal(wb.runTitle(null), "");
});

test("fmtClock mirrors ui::render::fmt_clock", () => {
  const wb = WBRun;
  // The four values the Rust test pins (`fmt_clock_formats_mm_ss`).
  assert.equal(wb.fmtClock(5 * 1000), "0:05");
  assert.equal(wb.fmtClock((12 * 60 + 43) * 1000), "12:43");
  assert.equal(wb.fmtClock(45 * 60 * 1000), "45:00");
  assert.equal(wb.fmtClock((72 * 60 + 5) * 1000), "72:05");
});

test("phaseClock counts from the document's anchor and shows the budget only when executing", () => {
  const wb = WBRun;
  const run = wb.fromSnapshot(RUNNING);
  const now = Date.parse(RUNNING.phase.since) + (12 * 60 + 43) * 1000;
  assert.equal(wb.phaseClock(run, now), "12:43 / 45:00");

  // Planning has no budget of its own — a bare clock, as the console prints it.
  const planning = wb.fromSnapshot({
    ...RUNNING,
    phase: { ...RUNNING.phase, state: "planning" },
  });
  assert.equal(wb.phaseClock(planning, now), "12:43");

  // A disabled cap is `0`: never a misleading `/ 0:00` ceiling.
  const uncapped = wb.fromSnapshot({
    ...RUNNING,
    issues: [{ ...RUNNING.issues[0], budget_min: 0 }],
  });
  assert.equal(wb.phaseClock(uncapped, now), "12:43");
});

test("phaseClock renders nothing without an anchor and never a negative clock", () => {
  const wb = WBRun;
  // A document from a build before the anchor existed, or a run already in
  // flight: say nothing rather than fabricate a 0:00 that looks like a fresh run.
  assert.equal(wb.phaseClock(wb.fromSnapshot({ ...RUNNING, phase: { active: 350, state: "executing" } }), 1), "");
  assert.equal(wb.phaseClock({ since: "not a date" }, 1), "");
  assert.equal(wb.phaseClock(null, 1), "");
  // The anchor is the run HOST's clock and `now` is the browser's: skew reads 0:00.
  const run = wb.fromSnapshot(RUNNING);
  assert.equal(wb.phaseClock(run, Date.parse(RUNNING.phase.since) - 30_000), "0:00 / 45:00");
});

// --- the plan's own issue key (the trailer) ---------------------------------
// The panel keys the plan PROSE on the trailer the planner writes
// (crates/ralphy-adapter-support/src/resume.rs `plan_trailer`), because the file
// on disk belongs to the previous issue for the whole planning phase of the next.
const TRAILER = (n) => `<!-- ralphy-plan: issue=${n} -->`;

// The trailer is NOT required to be the last line — the executor appends
// `## Notes & decisions` / `## Handoff` after it while it works, and the Rust
// resume detector's last-line rule would make the prose vanish the moment
// execution wrote its first note.
test("planTrailerIssue reads the issue the plan says it is for", () => {
  const wb = WBRun;
  // [case, plan markdown, expected issue]
  const rows = [
    ["the trailer", `# Plan for #72\n\n## Steps\n- [ ] a\n\n${TRAILER(72)}\n`, 72],
    // Tolerant of the spacing a hand edit or a planner may produce.
    ["tight spacing", "<!--ralphy-plan:issue=8-->", 8],
    ["empty prose", "", null],
    ["null", null, null],
    ["undefined", undefined, null],
    ["prose that names no issue", "# Plan for #72\n\n## Steps\n- [ ] a\n", null],
    [
      "sections appended after the trailer",
      `# Plan for #72\n\n## Steps\n- [x] a\n\n${TRAILER(72)}\n\n## Handoff\ndone\n`,
      72,
    ],
    [
      "the LAST trailer when the prose quotes an earlier one",
      `## Notes\nthe old plan ended with ${TRAILER(71)}\n\n${TRAILER(72)}\n`,
      72,
    ],
  ];
  for (const [name, md, want] of rows) {
    assert.equal(wb.planTrailerIssue(md), want, name);
  }
});

test("planBelongsTo answers the question the panel actually asks", () => {
  const wb = WBRun;
  const md = `# Plan for #72\n\n${TRAILER(72)}\n`;
  assert.equal(wb.planBelongsTo(md, 72), true);
  // …and refuses the previous issue's plan, which is the whole defect: the file
  // still holds #71's plan while the run is planning #72.
  assert.equal(wb.planBelongsTo(md, 71), false);
  // Unkeyed prose belongs to nobody — a half-written plan is not this issue's.
  assert.equal(wb.planBelongsTo("# Plan for #72\n", 72), false);
  // No issue to compare against is not a match either (never "belongs to null").
  assert.equal(wb.planBelongsTo(md, null), false);
  assert.equal(wb.planBelongsTo(md), false);
});

test("planBelongsTo compares by VALUE, so a string issue number still matches", () => {
  const md = `x\n${TRAILER(350)}\n`;
  assert.equal(WBRun.planBelongsTo(md, "350"), true);
});

// --- the plan's verdict, mirrored from the Rust that decides -----------------
// The board's plan pill must agree with the runner: infeasible is zero open and
// zero checked steps (runner/phases/plan.rs), the reason is the prose under
// `## Feasible…` (`handoff::infeasible_reason`), and a bundle verdict is a heading
// other than `Feasible: yes` with that reason containing "bundle"
// (`handoff::is_bundle_verdict`).
const FEASIBLE_PLAN = `# Plan for #350: a real one

## Feasible: yes
The ground is all present on this branch.

## Steps
- [x] done already
- [ ] still to do

<!-- ralphy-plan: issue=350 -->
`;

const BUNDLE_PLAN = `# Plan for #7: too much

## Feasible: no
The issue bundles six PRD tasks; split into W1-T01..T06.

## Steps

<!-- ralphy-plan: issue=7 -->
`;

test("planSummary reads the trailer, the steps and the verdict together", () => {
  const s = WBRun.planSummary(FEASIBLE_PLAN);
  assert.equal(s.issue, 350);
  assert.equal(s.steps, 2);
  assert.equal(s.openSteps, 1);
  assert.equal(s.infeasible, false);
  assert.equal(s.needsSplit, false);
  assert.equal(s.heading, "Feasible: yes");
  assert.ok(s.reason.includes("ground is all present"), s.reason);
});

test("a plan with no steps is infeasible, whatever its heading claims", () => {
  const wb = WBRun;
  // The runner's own test: a plan with no step at all IS the refusal, so the
  // board must not call it ready.
  const lying = "## Feasible: yes\nlooks fine\n\n## Steps\n\n<!-- ralphy-plan: issue=9 -->";
  assert.equal(wb.planSummary(lying).infeasible, true);
  assert.equal(wb.planSummary(lying).needsSplit, false);
});

test("a plan with every step checked was executed, not refused", () => {
  // The runner sends this plan to the gates, so it is neither infeasible nor a
  // bundle, even when its prose says "Not a bundle".
  const done =
    "## Feasible: yes\nNot a bundle: one crate.\n\n## Steps\n- [x] all done\n\n<!-- ralphy-plan: issue=9 -->";
  const s = WBRun.planSummary(done);
  assert.equal(s.openSteps, 0);
  assert.equal(s.infeasible, false);
  assert.equal(s.needsSplit, false);
});

test("a feasible heading is never a bundle, whatever its prose says", () => {
  const md = "## Feasible: yes\nNot a bundle: one crate.\n\n## Steps\n\n<!-- ralphy-plan: issue=9 -->";
  assert.equal(WBRun.planSummary(md).needsSplit, false);
});

test("a bundle verdict is recognised as needing a split", () => {
  const s = WBRun.planSummary(BUNDLE_PLAN);
  assert.equal(s.issue, 7);
  assert.equal(s.openSteps, 0);
  assert.equal(s.infeasible, true);
  assert.equal(s.needsSplit, true);
  assert.ok(s.reason.includes("split into W1-T01"), s.reason);
});

test("isBundleReason keys on the literal word, case-insensitively", () => {
  const wb = WBRun;
  assert.equal(wb.isBundleReason("This BUNDLES two tasks"), true);
  assert.equal(wb.isBundleReason("under-specified: no acceptance criteria"), false);
  assert.equal(wb.isBundleReason(""), false);
  assert.equal(wb.isBundleReason(), false);
});

test("a missing Feasible section yields no reason rather than a wrong one", () => {
  const wb = WBRun;
  const s = wb.planSummary("# Plan\n\n## Steps\n- [ ] a\n\n<!-- ralphy-plan: issue=4 -->");
  assert.equal(s.heading, "");
  assert.equal(s.reason, "");
  assert.equal(s.infeasible, false);
});

// A plan.md written on Windows, or checked out with `core.autocrlf`. The trailing
// `\r` used to defeat the step regex entirely — every step vanished and the plan
// read as infeasible, on a file the operator could see was full of steps.
test("steps survive CRLF line endings", () => {
  const wb = WBRun;
  const crlf = FEASIBLE_PLAN.replaceAll('\n', "\r\n");
  assert.deepEqual(
    wb.parseSteps(crlf).map((s) => s.status),
    ["checked", "open"],
  );
  assert.equal(wb.parseSteps(crlf)[1].text, "still to do", "no stray carriage return in the text");
  const s = wb.planSummary(crlf);
  assert.equal(s.openSteps, 1);
  assert.equal(s.infeasible, false);
  assert.equal(s.issue, 350);
  assert.equal(s.heading, "Feasible: yes");
  // …and the reason comes back normalised, with no carriage return left in it.
  assert.equal(s.reason, "The ground is all present on this branch.");
});

test("a CRLF plan's sections come back with LF bodies", () => {
  const wb = WBRun;
  const crlf = "## Notes\nfirst\nsecond\n\n## Steps\n- [ ] a\n".replaceAll('\n', "\r\n");
  assert.equal(wb.section(crlf, "Notes"), "first\nsecond");
});

test("planSummary of nothing is a shape, not a crash", () => {
  const wb = WBRun;
  for (const md of ["", null, undefined]) {
    const s = wb.planSummary(md);
    assert.equal(s.issue, null, JSON.stringify(md));
    assert.equal(s.steps, 0);
    // Zero steps reads as infeasible, which is why the CALLER must key on
    // `issue` first: no trailer means there is no plan to judge at all.
    assert.equal(s.infeasible, true);
  }
});

test("the pill says what the operator must not have to open a modal to learn", () => {
  const wb = WBRun;
  const ready = wb.planSummary(FEASIBLE_PLAN);
  const bundle = wb.planSummary(BUNDLE_PLAN);
  assert.equal(wb.planPillLabel(ready), "plan ready");
  assert.equal(wb.planPillWarns(ready), false);
  assert.equal(wb.planPillLabel(bundle), "needs split");
  assert.equal(wb.planPillWarns(bundle), true);
  // A plan for a CLOSED issue is residue, not an invitation — and that outranks
  // its own verdict, because the issue is the thing that is over.
  assert.equal(wb.planPillLabel(ready, false), "leftover plan");
  assert.equal(wb.planPillWarns(ready, false), true);
});

test("an infeasible plan that is not a bundle says so in its own words", () => {
  const wb = WBRun;
  const s = wb.planSummary(
    "## Feasible: no\nUnder-specified: no acceptance criteria.\n\n## Steps\n\n<!-- ralphy-plan: issue=5 -->",
  );
  assert.equal(wb.planPillLabel(s), "not feasible");
  assert.equal(wb.planPillWarns(s), true);
});

test("a noticed step is visually distinct from a checked one", () => {
  const wb = WBRun;
  assert.notEqual(wb.stepGlyph("noticed"), wb.stepGlyph("checked"));
  assert.equal(wb.stepClass("noticed"), "st-noticed");
  assert.equal(wb.stepClass("checked"), "st-checked");
});

test("an unknown status falls back to open rather than vanishing", () => {
  const wb = WBRun;
  assert.equal(wb.stepGlyph("tomorrows_status"), wb.stepGlyph("open"));
  assert.equal(wb.stepLabel("tomorrows_status"), wb.stepLabel("open"));
  assert.equal(wb.stepClass("tomorrows_status"), "st-open");
});

test("a status naming an Object.prototype member still falls back to open", () => {
  const wb = WBRun;
  for (const evil of ["toString", "constructor", "hasOwnProperty"]) {
    assert.equal(wb.stepGlyph(evil), wb.stepGlyph("open"), evil);
    assert.equal(wb.stepLabel(evil), wb.stepLabel("open"), evil);
    assert.equal(wb.stepClass(evil), "st-open", evil);
  }
});

test("parseSteps reads the three markers in order (the file:// demo seed)", () => {
  const steps = WBRun.parseSteps("## Steps\n- [ ] a\n- [x] b\n- [!] c\nprose\n- not a step\n");
  assert.deepEqual(
    steps.map((s) => s.status),
    ["open", "checked", "noticed"],
  );
  assert.deepEqual(
    steps.map((s) => s.text),
    ["a", "b", "c"],
  );
});

// --- verb chrome (#331) -----------------------------------------------------

test("verbLockTitle states each verb's OWN description when nothing holds the lock", () => {
  const wb = WBRun;
  // Per-verb equality, not just "non-empty": a helper returning "x" for all
  // three would satisfy a length check while saying nothing about the verb.
  for (const verb of ["run", "triage", "push"]) {
    const title = wb.verbLockTitle(verb, "");
    assert.equal(title, wb.VERB_TITLE[verb], verb);
    assert.ok(!/lock/iu.test(title), `an unlocked verb must not claim a lock: ${title}`);
  }
  assert.equal(new Set(["run", "triage", "push"].map((v) => wb.verbLockTitle(v, ""))).size, 3);
});

test("verbLockTitle states the reason VERBATIM when the lock is held", () => {
  const reason = "A run is active in this project. These controls work again when it finishes.";
  assert.ok(WBRun.verbLockTitle("triage", reason).includes(reason));
});

test("verbLockTitle falls back for an unknown verb rather than reading undefined", () => {
  const wb = WBRun;
  assert.ok(wb.verbLockTitle("nope", "").includes("nope"));
  // A verb naming an Object.prototype member must not hand back a function —
  // the same guard the status tables carry above.
  for (const evil of ["toString", "constructor", "hasOwnProperty"]) {
    const title = wb.verbLockTitle(evil, "");
    assert.equal(typeof title, "string", evil);
    assert.ok(title.includes(evil), `${evil}: ${title}`);
  }
});

test("exitNote truncates a runaway last line instead of growing without bound", () => {
  const wb = WBRun;
  const note = wb.exitNote("run", 1, "z".repeat(5000));
  assert.ok(note.length < 300, `note length ${note.length}`);
  assert.ok(note.endsWith("…"), note.slice(-20));
});

// The negative control: a note generator that never stays silent is not a gate
// — it would raise a refusal banner on every successful run.
test("exitNote is EMPTY for a clean exit, whatever the last line said", () => {
  assert.equal(WBRun.exitNote("run", 0, "anything"), "");
});

test("exitNote names the verb and carries the CLI's last line on a refusal", () => {
  assert.equal(
    WBRun.exitNote("triage", 1, "working tree … is not clean"),
    "Could not triage (exit 1): working tree … is not clean",
  );
});

test("exitNote renders a missing code as unknown, never as `exit null`", () => {
  const wb = WBRun;
  for (const code of [null, undefined]) {
    assert.equal(wb.exitNote("push", code, ""), "Could not push (exit unknown)");
  }
});

// The issue statuses of the run catalog, read from the file itself.
const catalogStatuses = () =>
  JSON.parse(readFileSync(new URL("../../../assets/wording/run.json", import.meta.url), "utf8"))
    .values["issue-status"];

test("catalog wording: each issue status takes its icon and text, an unknown name stays raw", () => {
  for (const [key, w] of Object.entries(catalogStatuses())) {
    assert.equal(WBRun.stateGlyph(key), w.icon, key);
    assert.equal(WBRun.stateLabel(key), w.text, key);
  }
  assert.equal(WBRun.stateLabel("sleep"), "usage limit — sleeping");
  assert.equal(WBRun.stateLabel("toString"), "toString");
  assert.equal(WBRun.stateGlyph("no_such_status"), "no_such_status");
});

test("a sleeping run shows its reset in the zone of the browser", () => {
  const target = Math.floor(Date.now() / 1000) + 3600;
  const text = WBRun.sleepText({ reset: "as the run host reads it", target_epoch: target });
  assert.ok(text.startsWith(`waiting for reset ~${clockTime(target * 1000)} · `), text);
  // A snapshot with no instant has only the text of its host.
  assert.match(WBRun.sleepText({ reset: "15:00", target_epoch: 0 }), /^waiting for reset ~15:00 · /u);
});
