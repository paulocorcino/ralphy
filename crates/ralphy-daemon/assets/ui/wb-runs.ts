/* ---------------------------------------------------------------------------
   ralphy workbench shell — Runs model

   The Runs panel shows what's *running* in ralphy for the open project. Its data
   is exactly what a backend would fold from the CloudEvents bus (ADR-0019): one
   entry per `runid` (the correlation key), carrying the ordered issue queue with
   per-issue status, the live phase, and the current issue's `plan.md`.

   A project can host more than one concurrent run (two `ralphy run` processes),
   so the panel offers a run picker. Below it, the issue *trail* (`#71 — #72 …`)
   renders each issue with its status glyph; below that, the plan viewer shows the
   fixed `## Steps` block plus a dropdown to read any other `##` section.

   This file holds:
     • WBRun         — pure helpers (status → glyph/label, plan slicing, sleep),
   faithful to ralphy's real vocabulary:
     - IssueStatus (crates/ralphy-cli/src/runstate/state.rs): planning, executing,
       done, skipped, blocked, infeasible, needs_split, non_green, hitl.
     - plan steps are `- [ ]`/`- [x]` checkboxes (open/checked).
     - "sleep" = a usage-limit reset wait (run.sleep_started/ended; target_epoch
       is the wake anchor), a run-level phase that overlays the active issue.
   Issue-status glyphs and labels come from the run catalog (wb-wording.ts).
--------------------------------------------------------------------------- */

import { issueStatus, statusWording } from "./wb-wording.ts";
import {
  FEASIBLE_HEAD,
  FEASIBLE_YES,
  PLAN_TRAILER_RE,
  feasibleHeading,
  feasibleReason,
  headings,
  isBundleReason,
  parseSteps,
  planBelongsTo,
  planPillLabel,
  planPillWarns,
  planSummary,
  planTrailerIssue,
  section,
} from "./wb-runs-plan.ts";

/** One `runs.list` document: a run's snapshot (crates/ralphy-run-snapshot
 * `RunSnapshot`). The daemon sends it as the run wrote it. */
export type RunSnapshot = {
  v: number;
  runid: string;
  pid?: number;
  title?: string;
  repo?: string;
  branch?: string;
  plan_agent?: string;
  exec_agent?: string;
  started_at?: string;
  plan_path?: string;
  queue?: { total?: number; order?: number[]; stop_before?: number | null };
  issues?: {
    number: number;
    title?: string;
    status: string;
    kind?: string | null;
    blocked_by?: number[];
    model?: string | null;
    effort?: string | null;
    budget_min?: number | null;
  }[];
  phase?: {
    active?: number | null;
    state?: string;
    since?: string | null;
    sleep?: RunSleep | null;
    final_summary?: string | null;
    // The run agent's own state from its hooks: absent from an older run and
    // from a vendor with no hooks.
    agent?: { state: string; since: string; detail?: string } | null;
  };
  plan?: { issue?: number | null; steps?: { text?: string; status?: string }[] };
  tokens?: RunTokens[];
};

/** The tokens one finished phase spent (`tokens` of the snapshot). */
export type RunTokens = {
  issue?: number | null;
  phase: string;
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
};

/** A usage-limit wait: `target_epoch` is the wake time in Unix seconds. */
export type RunSleep = { reset?: string | null; target_epoch?: number };

/** A run of the panel, mapped from its snapshot (`fromSnapshot`). */
export type Run = {
  runid: string;
  face: string;
  agent: string;
  branch: string;
  base: string;
  phase: string;
  active: number | null;
  since: string;
  startedAt: string;
  completed: number;
  queueTotal: number;
  sleep: RunSleep | null;
  /** The run agent's state (`phase.agent`), or null when the run has none. */
  agentState: { state: string; since: string; detail?: string } | null;
  planPath: string;
  planMd: string;
  steps: PlanStep[];
  planIssue: number | null;
  planReadFailed: boolean;
  issues: Issue[];
  tokens: RunTokens[];
};

/** One issue of a run's queue. */
export type Issue = {
  number: number;
  title: string;
  status: string;
  blockedBy: number[];
  model: string | null;
  effort: string | null;
  budgetMin: number | null;
};

/** One `- [ ]`/`- [x]` step of a plan. */
export type PlanStep = { text: string; status: string };

/** The run agent's state of a snapshot, or null when it has none. */
function agentOf(doc: RunSnapshot): Run["agentState"] {
  return doc.phase?.agent ?? null;
}

/** Where the run is: the phase, the issue it works on, and the clock's anchor. */
// The phase a snapshot names, or `starting` before its first phase event.
function phaseState(state: string | undefined): string {
  return state === undefined || state === "" ? "starting" : state;
}

function phaseFields(doc: RunSnapshot): Pick<Run, "phase" | "active" | "since" | "sleep"> {
  return {
    phase: phaseState(doc.phase?.state),
    active: doc.phase?.active ?? null,
    // When the current phase began (ADR-0047 amendment): the anchor the panel's
    // clock counts from. Absent in a document written by an older build, and
    // `phaseClock` renders nothing rather than guessing.
    since: doc.phase?.since ?? "",
    sleep: doc.phase?.sleep ?? null,
  };
}

/** The plan of the run: its path, the text (read later) and the steps. */
function planFields(
  doc: RunSnapshot,
): Pick<Run, "planPath" | "planMd" | "steps" | "planIssue" | "planReadFailed"> {
  return {
    planPath: doc.plan_path ?? "",
    planMd: "",
    // Steps come from the DOCUMENT, not from a plan.md read: they survive a
    // deleted/unreadable plan and are already accumulated when the panel opens.
    steps: (doc.plan?.steps ?? []).map((s) => ({
      text: s.text ?? "",
      status: s.status === undefined || s.status === "" ? "open" : s.status,
    })),
    planIssue: doc.plan?.issue ?? null,
    planReadFailed: false,
  };
}

// Workbench-only states over the catalog's: a sleeping active issue, an issue not started.
const OVERLAY_GLYPH: Record<string, string> = { sleep: "🌙", pending: "○" };
const OVERLAY_LABEL: Record<string, string> = {
  sleep: "usage limit — sleeping",
  pending: "pending",
};

function overlay(table: Record<string, string>, name: string): string | undefined {
  return Object.hasOwn(table, name) ? table[name] : undefined;
}

function catalogWording(name: string) {
  const key = issueStatus(name);
  return key === null ? undefined : statusWording(key);
}

export const WBRun = {
  // An issue status takes its icon and text from the run catalog; an unknown
  // name shows as it is.
  stateGlyph(name: string) {
    return catalogWording(name)?.icon ?? overlay(OVERLAY_GLYPH, name) ?? name;
  },
  stateLabel(name: string) {
    return catalogWording(name)?.text ?? overlay(OVERLAY_LABEL, name) ?? name;
  },
  // per-step vocabulary (#330). The document ships `plan.steps[].status` as a
  // string in the ADR-0019 `plan.step` vocabulary; an unknown one falls back to
  // `open` rather than vanishing. Pinned from Rust by
  // `runstate::snapshot::tests::every_step_status_is_known_to_the_runs_panel`.
  STEP_GLYPH: {
    open: "⬜",
    checked: "✅",
    noticed: "⚠️",
  } as Record<string, string>,
  STEP_LABEL: {
    open: "open",
    checked: "done",
    noticed: "noticed a problem",
  } as Record<string, string>,
  // `Object.hasOwn`, never `in`/truthiness: a status of "toString" would
  // otherwise reach Object.prototype and defeat the fallback entirely.
  stepKey(status: string) {
    return Object.hasOwn(this.STEP_GLYPH, status) ? status : "open";
  },
  stepGlyph(status: string) {
    return this.STEP_GLYPH[this.stepKey(status)];
  },
  stepLabel(status: string) {
    return this.STEP_LABEL[this.stepKey(status)];
  },
  stepClass(status: string) {
    return "st-" + this.stepKey(status);
  },

  // terminal per-issue statuses — these won't change further. MUST mirror
  // IssueStatus::is_terminal (crates/ralphy-cli/src/runstate/state.rs); every
  // name here is a `status_wire` string the run snapshot ships verbatim.
  TERMINAL: new Set([
    "planned",
    "done",
    "skipped",
    "blocked",
    "infeasible",
    "needs_split",
    "non_green",
    "hitl",
  ]),

  // The visual state of one issue *within its run*: a terminal status as-is; the
  // active issue reflects the live phase (planning/executing, or sleep when the
  // whole run is parked on a usage limit); everything else is pending.
  issueState(run: Run | null | undefined, iss: Issue | null | undefined) {
    // tolerate a null run / iss: the :class binding can re-run mid-transition
    // (project switch) after the run is gone but before the node unmounts.
    if (run == null || iss == null) return "pending";
    if (this.TERMINAL.has(iss.status)) return iss.status;
    if (iss.number === run.active) {
      if (run.phase === "sleeping") return "sleep";
      return iss.status === "planning" ? "planning" : "executing";
    }
    return "pending";
  },
  glyph(run: Run, iss: Issue) {
    return this.stateGlyph(this.issueState(run, iss));
  },

  runPhaseLabel(run: Run) {
    switch (run.phase) {
      case "starting":
        return "starting…";
      case "planning":
        return "planning #" + run.active;
      case "executing":
        return "executing #" + run.active;
      case "sleeping":
        return "sleeping · usage limit";
      case "consolidating":
        return "consolidating knowledge";
      default:
        return run.phase || "idle";
    }
  },

  // --- what is running, and for how long ---------------------------------
  // The model/effort segment, a mirror of `ui::render::model_effort_seg` — the
  // CLI's console has printed `model / effort` since ADR-0006 and this is the
  // same fact on the same run, so it must read the same way. An absent effort is
  // simply omitted; an absent model yields "" and the CALLER degrades.
  modelEffort(model: string | null | undefined, effort: string | null | undefined) {
    const m = (model ?? "").trim();
    const e = (effort ?? "").trim();
    if (!m) return "";
    return e ? `${m} / ${e}` : m;
  },
  // The issue the run is on. The document carries model/effort/budget PER ISSUE
  // (tier routing means #350 and #351 legitimately run different models), so
  // every render fact about "what is running now" is read off this one entry.
  activeIssue(run: Run) {
    if (run.active == null) return null;
    return run.issues.find((i: Issue) => i.number === run.active) ?? null;
  },
  // The picker's headline: WHICH MODEL is running, falling back to the vendor.
  // The fallback is the honesty rule, not a convenience — a queued issue carries
  // `model: null`, and so does a run before its first phase event. Naming the
  // vendor there is a true statement; inventing a model would not be.
  runTitle(run: Run | null | undefined) {
    if (run == null) return "";
    return (
      this.modelEffort(this.activeIssue(run)?.model, this.activeIssue(run)?.effort) ||
      run.agent ||
      ""
    );
  },
  // The line under it: the vendor is not lost when the title takes the model,
  // it MOVES here, in front of the phase it is driving.
  runIdentity(run: Run | null | undefined) {
    if (run == null) return "";
    return [run.agent, this.runPhaseLabel(run)].filter(Boolean).join(" · ");
  },
  // `M:SS`, minutes unbounded — a verbatim mirror of `ui::render::fmt_clock`
  // (`72:05`, not `1:12:05`). Same unit as the budget it is compared against,
  // and the same string the console prints for the same phase.
  fmtClock(ms: number) {
    const secs = Math.floor(Math.max(0, ms || 0) / 1000);
    return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
  },
  // How long the CURRENT phase has been running, from the document's own anchor
  // (`phase.since`, stamped by the snapshot writer on every phase change).
  //
  // The clock rule mirrors `render_active_line`: bare elapsed while planning,
  // `elapsed / budget` while executing under a real cap, and NEVER a `/ 0:00`
  // ceiling — a `budget_min` of 0 is a disabled cap, not a zero-minute one.
  //
  // `nowMs` is passed in rather than read here so the whole thing stays pure and
  // the caller owns the tick. A missing anchor renders "" (an older document, or
  // a run already in flight when this build shipped) — never a fabricated 0:00.
  phaseClock(run: Run | null | undefined, nowMs: number) {
    if (run == null || run.since === "") return "";
    const since = Date.parse(run.since);
    if (Number.isNaN(since)) return "";
    // Clamped: the anchor is the RUN HOST's clock and this is the browser's, so
    // a few seconds of skew must read as 0:00, never as a negative clock.
    const elapsed = this.fmtClock(Math.max(0, (nowMs || 0) - since));
    const budget = run.phase === "executing" ? this.activeIssue(run)?.budgetMin : null;
    // A run with no budget shows the clock alone.
    return budget != null && budget > 0
      ? `${elapsed} / ${this.fmtClock(budget * 60 * 1000)}`
      : elapsed;
  },

  // The plan.md folds, and the patterns they read, live in `wb-runs-plan.ts`.
  PLAN_TRAILER_RE,
  FEASIBLE_HEAD,
  FEASIBLE_YES,
  parseSteps,
  headings,
  planTrailerIssue,
  planBelongsTo,
  section,
  feasibleHeading,
  feasibleReason,
  isBundleReason,
  planSummary,
  planPillLabel,
  planPillWarns,

  // A human sleep line from the wake anchor: "waiting for reset ~20:15 · resumes
  // in ~2h 3m" (mirrors notifier.rs sleep formatting).
  sleepText(sleep: RunSleep | null | undefined) {
    if (!sleep) return "waiting for reset";
    const rem = Math.max(0, (sleep.target_epoch ?? 0) - Math.floor(Date.now() / 1000));
    const h = Math.floor(rem / 3600);
    const m = Math.floor((rem % 3600) / 60);
    const eta = h > 0 ? `~${h}h ${m}m` : `~${m}m`;
    const at =
      sleep.reset != null && sleep.reset !== ""
        ? sleep.reset
        : new Date((sleep.target_epoch ?? 0) * 1000).toLocaleTimeString([], {
            hour: "2-digit",
            minute: "2-digit",
          });
    return `waiting for reset ~${at} · resumes in ${eta}`;
  },

  // --- the run-snapshot wire shape (ADR-0047) ---------------------------
  // The daemon's `runs.list` answers with the snapshot documents verbatim. The
  // panel's run shape predates them (it was seeded), so one mapper bridges the
  // two — kept here, beside the vocabulary it speaks, rather than in app.ts.

  // A run's avatar. The document carries no face (it is the panel's chrome, not
  // the run's state), so it is derived from the runid — deterministic, so a run
  // keeps its face across every re-hydration and across a page reload.
  FACES: ["🦊", "🐼", "🦉", "🐙", "🐸", "🦝", "🐻", "🐨", "🦄", "🐝", "🐧", "🦋"],
  face(runid: string) {
    let h = 0;
    // oxlint-disable-next-line unicorn/prefer-code-point -- codePointAt changes an emoji run's face
    for (const ch of runid) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
    return this.FACES[h % this.FACES.length] ?? "";
  },

  // One `runs.list` document → the panel's run shape. `planMd` starts empty:
  // the document carries the plan's PATH, and the panel reads it through the
  // confined `file.read` verb (ADR-0047 §5).
  fromSnapshot(doc: RunSnapshot): Run {
    const issues = (doc.issues ?? []).map((i) => ({
      number: i.number,
      title: i.title ?? "",
      status: i.status,
      blockedBy: i.blocked_by ?? [],
      // The render facts, carried per issue. They have been on the wire since the
      // fold's `Planning`/`Executing` arms; this mapper used to drop them, which
      // is why the picker could only ever name the vendor. `?? null`, not `||`:
      // an empty model string is a fact the console renders, not an absence.
      model: i.model ?? null,
      effort: i.effort ?? null,
      budgetMin: i.budget_min ?? null,
    }));
    return {
      runid: doc.runid,
      face: this.face(doc.runid),
      agent: doc.exec_agent ?? "",
      branch: doc.branch ?? "",
      base: "",
      ...phaseFields(doc),
      startedAt: doc.started_at ?? "",
      completed: issues.filter((i: Issue) => this.TERMINAL.has(i.status)).length,
      // `??`, not `||`: a real total of 0 must stay 0, not be replaced.
      queueTotal: doc.queue?.total ?? issues.length,
      agentState: agentOf(doc),
      ...planFields(doc),
      issues,
      tokens: doc.tokens ?? [],
    };
  },

  // --- verb chrome (#331) -------------------------------------------------
  // What a run verb's plain description is when nothing holds the lock. The
  // gate is a HINT (the CLI is the authority), so these stay the same strings
  // the enabled buttons have always carried.
  VERB_TITLE: {
    run: "Start a run. You choose the agent and the branch.",
    triage: "Triage the backlog: label and plan open issues",
    push: "Send the queue snapshot to the events endpoint",
  } as Record<string, string>,
  // A disabled control that does not say why is just a control that stopped
  // working; the lock reason REPLACES the description rather than appending to
  // it, so the title answers the only question a dimmed button raises.
  // `hasOwn`, not a bare lookup: `verbLockTitle("constructor", "")` would
  // otherwise hand back Object's constructor instead of a string.
  verbLockTitle(verb: string, reason: string | null | undefined) {
    if (reason != null && reason !== "") return reason;
    return Object.hasOwn(this.VERB_TITLE, verb) ? this.VERB_TITLE[verb] : `${verb} on this project`;
  },
  // The panel's rendering of a terminal verb frame. Empty for a clean exit —
  // this is the whole guard against a success raising a refusal banner, so it
  // is the case the unit test pins first.
  // The last line is truncated: it is whatever the CLI happened to print, and
  // an unbounded string here becomes an unbounded box in the panel.
  EXIT_NOTE_TAIL: 200,
  exitNote(verb: string, code: number | null | undefined, lastLine: string | null | undefined) {
    if (code === 0) return "";
    const shown = code ?? "unknown";
    const note = `Could not ${verb} (exit ${shown})`;
    if (lastLine == null || lastLine === "") return note;
    const tail =
      lastLine.length > this.EXIT_NOTE_TAIL
        ? `${lastLine.slice(0, this.EXIT_NOTE_TAIL)}…`
        : lastLine;
    return `${note}: ${tail}`;
  },
};
