# ADE fixes and lint tool updates - Staged Execution Plan

<!-- scaffolded 2026-12-03 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Staged subagent execution (prompt chaining + gate checks). Do NOT run as one linear task.

0. **Pre-execution placeholder gate** (mandatory, before launching any stage). Run:
   ```
   python3 -c "import sys; sys.path.insert(0,'docs/plans'); from _verify import V; V.assert_no_placeholders('docs/plans/ade-fixes-and-lint-pins-1132-1137.md'); sys.exit(V.summarize())"
   ```
   If non-zero, abort and surface the offending lines. Fix or delete the flagged blocks; do NOT bypass.
1. **Parent** reads this plan end-to-end (orchestration needs the full picture).
   **Subagents** read only the sections their hand-off prompt names — never
   other stages' blocks. This split is a deliberate token optimization.
2. Run Stage 0 (Pre-flight). If any gate is red on the baseline, abort.
3. For each Stage N >= 1, launch a fresh subagent (see `## Executor adapter`):
   - prompt: the verbatim Hand-off prompt block for that stage
   - description: the stage title
   - foreground, sequential, `model` selected per Tier/Effort (see `## Executor adapter` mapping table)
4. On return, verify: build + gates clean, commit SHA present in `git log`,
   post-stage report written, scope respected (only declared files touched).
5. Green -> Mode handling:
   - autonomous: launch Stage N+1 immediately.
   - semi-autonomous: post the post-stage summary + `Resume? [y / edit / abort]`
     and wait. `y` -> launch Stage N+1; `edit` -> user adjusts the next
     hand-off then `y`; `abort` -> stop (committed work is preserved).
   Red -> apply the `## Execution policy` retry rule.
6. After the final stage, run `## End-to-end verification`, run the
   `## Reviewer gate` if not `none`, and emit the
   stage -> SHA -> report-path summary table.

Parent responsibilities (not delegable): launching stages in order, verifying
green between stages, running end-to-end verification, running the reviewer
gate if configured, producing the summary.

Resuming after a red stage: each hand-off prompt only assumes prior commits
exist in `git log`, not that they came from subagents. If Stage K was fixed
manually, relaunch Stage K+1 unchanged. Never re-run committed stages.

### Resource selection vocabulary (read before launching each stage)

Each stage declares `Tier:` (cognitive load) and `Effort:` (reasoning budget).
The executor at runtime maps these to the cheapest viable resource on its
platform that meets BOTH dimensions. The plan does NOT name models — that is
the executor's responsibility (it knows its own lineup and pricing).

**Tier:**
- `mechanical` — literal execution of a well-specified hand-off (rename, move,
  apply pattern from list). Smallest model that can follow the instruction.
- `standard` — typical coding within the declared file list, light judgment.
- `judgment` — scope decisions, semantic synthesis, non-obvious refactors.
- `critical` — security, public contract, data migration, irreversible changes.

**Effort:**
- `minimal` — no extended reasoning; cheapest setting.
- `standard` — default reasoning budget.
- `extended` — maximum reasoning budget the executor offers.

**Selection rule:** pick the cheapest model × reasoning combo on your platform
that meets or exceeds the declared Tier and Effort. Do NOT auto-promote on
retry — if a `mechanical` stage fails twice, the classification was wrong;
STOP and replan rather than silently escalating to a bigger model.

**Role defaults** (apply when not overridden by a stage block):
- Parent / orchestrator: `standard / standard`
- Stage 0 (pre-flight gates): `mechanical / minimal`
- Reviewer gate: `critical / extended`
- Stage N >= 1: declared per stage; absence defaults to `standard / standard`

## Execution policy (fixed defaults unless user overrode)
- Mode: autonomous
- Commit authorization: per-stage-direct
- On red: auto-retry-up-to-2 — cap of 2 retries; each retry passes the prior failure excerpt and narrows the instruction to the same file list. NEVER retry on scope violations, pre-commit hook rejections, or hook bypass attempts (escalate immediately). On exhaustion: stop and surface.
- Working-tree policy: stash-authorized — Stage 0 records and stashes the approved unrelated changes.
- Report policy: committed
- Reviewer: deep  # Seven stages and CI toolchain changes; session routing must retain daemon ownership
- Human-interaction stops: whenever execution halts awaiting a human decision (reviewer verdict `fail`/`blocked` after fix round; retry exhausted; scope violation / hook-bypass escalation; dirty-tree mid-run), the executor MUST call `PushNotification` BEFORE yielding control. Message format: `"Plan <slug>: <reason> — see <report-or-file path>"`. Do NOT notify on normal between-stage transitions or successful completion.

## Plan landing commit (mandatory before Phase 2)
Before launching Stage 1, the planner (NOT a subagent) makes a single commit
that lands this plan and its support artifacts. This is plan setup, not
feature work — isolating it here keeps Stage 0 and Stage 1+ scope-clean.

**Pre-check (mandatory):** before staging anything, inspect `C:/Dev/ralphy/.gitignore`.
The Plan landing commit assumes `docs/plans/` is **trackable**. Two cases:

- If `.gitignore` ignores `docs/plans/` wholesale (e.g. a `docs/plans/` line),
  **narrow the rule to ignore only logs**: replace that line with
  `docs/plans/logs/`. The plan file, `_verify.py`, and verify scripts MUST be
  versioned; only gate logs are excluded. Do NOT use `git add -f` to bypass —
  the rule itself needs fixing.
- If `.gitignore` does not ignore `docs/plans/`, just append `docs/plans/logs/`
  if not already present.

The landing commit MUST contain:
1. `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md` — this plan file.
2. `C:/Dev/ralphy/docs/plans/_verify.py` — vendored verify primitives; the planner
   copies this from the staged-plan skill source as part of Phase 1.5 if not
   already present in the repo. Stage scripts import it via
   `sys.path.insert(0, 'docs/plans'); from _verify import V`.
3. `C:/Dev/ralphy/docs/plans/_report-template.md` — scaffolded alongside the plan;
   subagents copy it as the starting structure for post-stage reports.
4. Any `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-N.py` and
   `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-e2e.py` scripts the plan declares.
5. `C:/Dev/ralphy/.gitignore` with the narrowed/added rule from the pre-check above
   (plus the report-ignoring pattern when report-policy = `gitignored`).

Suggested subject:
`chore(plans): land ade-fixes-and-lint-pins-1132-1137 staged plan + verify scripts`

The planning task stops after this commit. Phase 2 begins only on a later execution request.
The approved docs/WISHLIST.md remains untracked until Stage 0 applies stash-authorized.
Existing ignored local plan artifacts remain locally excluded by exact path in .git/info/exclude.
New plans and reports are trackable; only logs are excluded by the shared .gitignore rule.

## Logs policy
Gate execution logs are written to `C:/Dev/ralphy/docs/plans/logs/<prefix>-<ts>.log`
on every `run_gate()` call. They are **local evidence artifacts, not
versioned**: `docs/plans/logs/` is gitignored via the Plan landing commit.
Reports (committed alongside each stage) capture the deviations and
judgments needed for PR review; raw logs are kept locally for forensics.

## Executor adapter

Each stage runs in a fresh context window via whatever delegated-agent
mechanism the executor provides (Claude Code: `Agent` tool with
`subagent_type: general-purpose`, foreground, sequential; Codex / others: the
equivalent fresh-window mechanism, or inline in a clean session if no delegate
mechanism exists).

**Model & effort selection:** the plan declares `Tier:` and `Effort:` per stage
(see `## Execution model` § Resource selection vocabulary). The executor maps
those to its own model lineup, picking the cheapest viable combo. The plan
itself names no model — only the executor knows what's available and what it
costs.

Select resources at runtime from the declared Tier and Effort. This plan prescribes no model names.
For Codex, use collaboration.spawn_agent for one fresh stage context, sequentially; do not spawn nested agents.
Respect the active host instructions for model selection. Stage agents inherit the parent settings when no override is authorized.
The parent executes Stage 0 and the final audits itself.

Roles when no stage-level override is present:
- Parent / orchestrator: `standard / standard`
- Stage 0: `mechanical / minimal`
- Reviewer gate: `critical / extended`
- Stage N >= 1: as declared; default `standard / standard`

## Hand-off conventions (apply to every stage)

**Authorization:**
- MAY commit directly after all verifications pass.
- MAY NOT push.
- MAY NOT modify files outside the stage's declared file list.
- MAY NOT touch pre-existing unrelated working-tree edits.
- MAY NOT skip gates or use --no-verify / bypass hooks.
- MAY NOT spawn nested subagents (no Agent calls inside this stage).

**Scope discipline:**
- If the stage appears to require files outside the declared list, STOP and
  report. Do NOT silently expand scope.
- If pre-existing test/build failure is unrelated to this stage, STOP and
  report. Do NOT fix it.

**Failure protocol:**
- Gate fails within declared scope -> fix within scope and re-run the gate.
- Any STOP condition above -> return to parent with a clear reason.

**Return to parent:**
- Per-file summary with actual grep-found locations.
- Gate results (pass/fail + snippets).
- Commit SHA + subject.
- Deviations from the plan, if any.
- Path to the post-stage report written to disk.

## Context
Plan the implementation of [#1133](https://github.com/paulocorcino/ralphy/issues/1133),
[#1134](https://github.com/paulocorcino/ralphy/issues/1134),
[#1135](https://github.com/paulocorcino/ralphy/issues/1135),
[#1136](https://github.com/paulocorcino/ralphy/issues/1136),
[#1137](https://github.com/paulocorcino/ralphy/issues/1137) and
[#1132](https://github.com/paulocorcino/ralphy/issues/1132).
Their open issue bodies and empty comment threads were read on 2026-12-03.
Stages 1-4 are independent UI deliveries; Stage 5 establishes canonical daemon replies;
Stage 6 uses them for the live page and automatic read trigger. Stage 7 updates tooling last.
All stages depend on the previous stage's green gate, not on its conversation context.

The repo's ports/adapters boundaries, existing event routes and persisted registry rename owner stay in place.
No vendor integration, new public API, publishing, release or installed-daemon update is part of this track.
Write repository content, reports and commit messages in English. The user approved scaffold and its landing
commit on main, with stash-authorized for the unrelated untracked docs/WISHLIST.md. Do not stash it in Phase 1.5.

One fragment, changelog.d/ade-fixes-1132-1137.md, covers this single review track. Recheck its total prose
length after every extension (140 characters), using a concise collective capability sentence if needed.
If the eventual delivery is split into PRs, each PR needs its own fragment before that separate submission.


## Alternatives considered
A single stage for #1135 would combine routing, attention, file observation and browser identity. Two stages make the daemon contract independently testable before the page consumes it. Tool updates come last so formatter changes remain separate from behavior changes.

## Global conventions
- Build gate: `cargo build --locked --workspace` (also covered by the full gate).
- Lint/test gates: `cargo run -q -p xtask -- gate --fast` during each stage; `cargo run -q -p xtask -- gate` at Stage 0, Stage 7 and end-to-end. Every executed row must be ok and the gate must exit 0; only skips declared by the gate mode or docs scope are allowed. MISSING fails. On a failure rerun the command on the first line of target/gate/<step>.log, then run the stage audit.
- Invariants: English prose, existing crate boundaries, registry-owned aliases, no new protocol shapes or browser alias store, component-local key handling, sanitized HTML/text DOM, no new vendor assets. Read CONTEXT.md before naming; import type for types; keep markup to bindings.
- Commit style: ONE commit per stage that includes BOTH the code changes AND
  the post-stage report file. The report is staged alongside code; there is
  no separate "report commit". Stage 7 may use the declared formatter-only commit exception. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`
  (use only an identity actually supplied by the executor; do not invent a person or address).
- Report content: do NOT include the stage's own commit SHA in the report
  body (impossible: the file is part of the commit). The parent emits the
  canonical stage->SHA mapping in the End-to-end summary table.
- Staging: only files the stage declares PLUS the stage's own
  `ade-fixes-and-lint-pins-1132-1137-stage-{N}-report.md`, by explicit path; never `git add -A`.

- Stage 7 may have a separate formatter-only commit, required by docs/BUILDING.md; its final commit includes the stage report. Required behavior-preserving splits may also have their own commit (ADR-0022). Audit the entire stage range in each case.
- Every new test must be observed red alone with a production mutation, followed by the applicable suite under that mutation to detect an existing owner test. Revert and rerun green. Commit body: `red: file mutation fails test`.
- Read docs/TESTING.md before tests; use a Rust helper child for PTY/subprocess output. Never use the person's daemon/store for tests. Do not run scripts/update-ralphy.ps1 in this track.
- Mandatory Rust verification after Stages 5-6: the stage checks plus the Windows workspace suite and doctests. Stage 7 uses the full gate, including the same suite and doctests. The final full gate is authoritative. Required commands are encoded in each verification script.
- A size/complexity failure in a touched file is in scope. Use its declared sibling file and a behavior-preserving split commit when necessary (ADR-0022), keep re-exports stable, and audit the whole stage range. Do not change lint baselines to pass.
- Optional files in a stage are an allowlist, not a requirement to create them. New test files must be imported by ui-tests/index.mjs. A new file beyond that list is a scope stop.
- The parent records the start SHA before each launch. Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-N.py --audit START_SHA --head END_SHA` after its commit(s). This checks all commits, report presence and clean tree without repeating green tests. Retry only the reported failure within the same scope.
- If PushNotification is unavailable, emit `<<HUMAN_REQUIRED>>` with the reason and report path before stopping for a human.


## Stage 0 - Pre-flight (mandatory, no feature work, no commit, no versioned report)
**Tier:** mechanical
**Effort:** minimal
Purpose: record baseline state and apply the working-tree policy so later
failures cannot be blamed on prior repo state. Plan support artifacts
(`_verify.py`, verify scripts, the plan file) are already committed via the
Plan landing commit before Phase 2 began.

**No versioned report:** Stage 0 must NOT write `ade-fixes-and-lint-pins-1132-1137-stage-0-report.md`
under `docs/plans/` — that would leave the working tree dirty and conflict
with `clean-required`. Baseline evidence goes to the gitignored logs dir;
the human-readable summary is returned to the parent.

1. Capture `git status` and the current HEAD SHA. Write them to
   `C:/Dev/ralphy/docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`. At planning time the only unrelated change was `?? docs/WISHLIST.md`. If execution starts with additional unrelated changes, stop and ask for their policy; do not silently include them in the authorized stash. If the tree is clean, do not create a stash:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-ade-fixes-and-lint-pins-1132-1137-pre" -- docs/WISHLIST.md`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run `cargo run -q -p xtask -- gate` on the resulting baseline. Save the complete table and exit code.
   Do not launch Stage 1 while any row is FAILED or MISSING.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green -> working tree must still be clean (or match the
   integrate-existing manifest); proceed to Stage 1.

<!-- BEGIN STAGE 1 -->
## Stage 1 - Keep the console tab menu inside the viewport
<!-- STAGE 1: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** One menu placement rule and its rendered-width boundary cases; no daemon contract changes.
<!-- STAGE 1: items -->
**Items:** #1133
<!-- STAGE 1: scope -->
**Scope:** The full list fits within the viewport; the ample-room anchor is unchanged; the regression test fails without the clamp.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-console-tabs.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-tabs.part.html`
- `crates/ralphy-daemon/assets/ui/styles/05-workspace.css`
- `crates/ralphy-daemon/ui-tests/wb-console-tabs-place.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-tab-menu.test.mjs`
- `crates/ralphy-daemon/ui-tests/index.mjs`
- `docs/DESIGN-SYSTEM.md`
- `changelog.d/ade-fixes-1132-1137.md`

<!-- STAGE 1: order -->
**Order of operations:**
1. Read AGENTS.md, docs/TESTING.md, docs/WORKBENCH-BUILD-GUIDE.md and the menu catalog in docs/DESIGN-SYSTEM.md. Locate `wbConsoleTabMenu.toggle` and the fixed `.console-tab-menu` rule.
2. Keep the existing left anchor when the measured menu fits. Open the menu, measure its real width through an Alpine ref after the next render, then clamp the left edge to the viewport with the existing 8 px margin. Do not assume that the 260 px minimum is its actual width. A width below the minimum must still fit: bound the menu width and allow its content to scroll. Keep the current vertical position.
3. Drive the real component in a table of ample room, overflow at the right, and a viewport narrower than the menu. Check the exact final position and the unchanged ample-room anchor. Extend the existing owner test, or use the declared focused test file and import it from index.mjs. Observe each added test red alone under removal of the clamp, then revert the mutation.
4. Create the single track changelog fragment, initially naming this capability. Later stages extend this same fragment, with a concise collective capability sentence within changelog.d/README.md. Check the last release ancestry before choosing fix versus internal. Do not create one fragment per stage.
5. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 1: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-1.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** The full list fits within the viewport; the ample-room anchor is unchanged; the regression test fails without the clamp.

<!-- STAGE 1: manual -->
**Manual verification (if any):** In an isolated scratch daemon, open the + menu at the right edge at 320 px and 960 px viewport widths, and at 1440 px with room to the right. Verify that the names and state labels are visible and that normal placement is unchanged. Record screenshot paths under .ralphy/screenshots/.

<!-- STAGE 1: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-1-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 1: handoff -->
**Hand-off prompt for Stage 1:**
> You are executing Stage 1 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 1 -->` and `<!-- END STAGE 1 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: this is the first feature stage; no prior stage commits exist beyond Stage 0 baseline.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 1 only - Keep the console tab menu inside the viewport. Items: #1133.
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. One commit per stage.
>
> Begin now.

<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Show each project read failure once
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Presentation of two existing read states stays inside the projects store and its markup.
<!-- STAGE 2: items -->
**Items:** #1134
<!-- STAGE 2: scope -->
**Scope:** Equal failure reasons produce one visible notice; independent failures remain scoped; stale lists remain visible and recover.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-projects-store.ts`
- `crates/ralphy-daemon/assets/ui/wb-projects-fleet.ts`
- `crates/ralphy-daemon/assets/ui/wb-projects-errors.ts`
- `crates/ralphy-daemon/assets/ui/index.html`
- `crates/ralphy-daemon/ui-tests/wb-projects-store.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-projects-errors.test.mjs`
- `crates/ralphy-daemon/ui-tests/index.mjs`
- `changelog.d/ade-fixes-1132-1137.md`

<!-- STAGE 2: order -->
**Order of operations:**
1. Read docs/TESTING.md, ADR-0070 D3 and the existing `reposFailed`, `readFleet` and `WBFail.notCurrent` behavior. The store is already at the file-size limit: put the display fold in the declared wb-projects-errors.ts module rather than growing a large method in the store.
2. Keep reposRead, fleetRead, their last good timestamps, retained lists and error ownership independent. Add one store presentation method that returns the displayed notices. Compare the underlying failed-read reasons, not formatted timestamps. When both fail for the same reason, show one notice naming projects and peers; if their last-good times differ, preserve that distinction inside the one notice. When only one fails, name Projects or Peers. Different reasons produce two scoped notices. Never erase a failure merely to hide its line.
3. Replace the two independent side-error bindings in index.html with iteration over the one presentation method. Keep every Alpine attribute to one member read or one call. Preserve the before-first-success error and the fleet 404 compatibility behavior.
4. Extend the existing read-state tests for equal reasons, different reasons, one failed read, initial failure, retained successful lists, recovery and differing last-good times. Exercise the notices consumed by markup rather than only comparing two internal strings. New focused tests must be imported from index.mjs. Prove the duplicate case red alone by restoring two independent display notices.
5. Extend the track fragment with the projects-panel capability, staying within its total prose limit.
6. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 2: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-2.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** Equal failure reasons produce one visible notice; independent failures remain scoped; stale lists remain visible and recover.

<!-- STAGE 2: manual -->
**Manual verification (if any):** Stop only the scratch daemon while a page has projects and peers loaded: the PROJECTS panel shows one scoped failure, with its previously read lists still present. Simulate a fleet-only error and confirm that the line names peers.

<!-- STAGE 2: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-2-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 2: handoff -->
**Hand-off prompt for Stage 2:**
> You are executing Stage 2 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 2 -->` and `<!-- END STAGE 2 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: Stages 1..1 committed (confirm with `git log --oneline -1`).
> Prior stages' work is reflected in: (1) the actual code state — run
> `git log --oneline -1` and `git diff HEAD~1 HEAD --stat` if you need
> to see what changed; (2) `## Critical files` in the plan (cross-stage index);
> (3) prior stage reports under `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-K-report.md` if you
> need detail on a specific surprise or deviation. Do NOT read other stages'
> BEGIN/END blocks for prior context — git is the source of truth.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 2 only - Show each project read failure once. Items: #1134.
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. One commit per stage.
>
> Begin now.

<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Render Markdown front matter as data
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Reuse the existing delimiter rule and the existing Markdown table style at one render entry point.
<!-- STAGE 3: items -->
**Items:** #1136
<!-- STAGE 3: scope -->
**Scope:** Metadata is visible above the body, creates no heading/outline entry, stays safe as text, and the complete original file remains editable and searchable.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-viewer-render.ts`
- `crates/ralphy-daemon/assets/ui/wb-viewer-front-matter.ts`
- `crates/ralphy-daemon/ui-tests/wb-viewer-render.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-viewer-front-matter.test.mjs`
- `crates/ralphy-daemon/ui-tests/index.mjs`
- `docs/DESIGN-SYSTEM.md`
- `changelog.d/ade-fixes-1132-1137.md`

<!-- STAGE 3: order -->
**Order of operations:**
1. Read the complete wb-notes-header.ts and its exported `splitFrontMatter`. Import that existing function; do not move or change its signature, and do not introduce a second delimiter rule. Read renderBody, the Markdown outline builder and the Find/Edit/Save paths.
2. In markdownBody, split only for rendering. Pass split.body to marked when a complete header exists, otherwise pass the original content. Build a table before the rendered body from split.inner using DOM nodes and textContent; reuse `.md-body table` styling. Never pass metadata values to marked or an unsanitized HTML sink. Use a literal source-data display; no additional YAML semantic parser is part of this scope.
3. Display top-level key/value source text, splitting a field at its first colon and retaining indented continuation lines as part of its value. Keep quotes, colons, Unicode and line breaks as data. Preserve non-field or malformed content visibly as source text rather than dropping it. Do not claim to implement YAML semantic parsing. Reuse the notes delimiter behavior for LF, CRLF and a closing delimiter at EOF; an unclosed opening delimiter remains ordinary Markdown.
4. Keep the original file content as the only editor/save source. The rendered metadata must participate in preview Find, and source Edit/Find/Save must continue to use the complete file, including the header. Metadata creates no heading and no outline entry; the body's heading still does.
5. Drive renderBody with real shipped marked and sanitizer behavior (not a fake that assumes the result). Table-drive a complete header, no header, an unclosed header, CRLF, quoted colons, multiline values and markup-looking values. A test must fail when markdownBody again parses the entire source. Register any new test file in index.mjs and record each isolated red mutation.
6. Extend the track fragment with the metadata-preview capability.
7. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 3: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-3.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** Metadata is visible above the body, creates no heading/outline entry, stays safe as text, and the complete original file remains editable and searchable.

<!-- STAGE 3: manual -->
**Manual verification (if any):** In the scratch ADE open a Markdown fixture with the issue example, search for a metadata value, enter Edit, save an unchanged file, and compare its bytes. The outline starts with the body heading. Repeat with an unclosed header.

<!-- STAGE 3: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-3-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 3: handoff -->
**Hand-off prompt for Stage 3:**
> You are executing Stage 3 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 3 -->` and `<!-- END STAGE 3 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: Stages 1..2 committed (confirm with `git log --oneline -2`).
> Prior stages' work is reflected in: (1) the actual code state — run
> `git log --oneline -2` and `git diff HEAD~2 HEAD --stat` if you need
> to see what changed; (2) `## Critical files` in the plan (cross-stage index);
> (3) prior stage reports under `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-K-report.md` if you
> need detail on a specific surprise or deviation. Do NOT read other stages'
> BEGIN/END blocks for prior context — git is the source of truth.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 3 only - Render Markdown front matter as data. Items: #1136.
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. One commit per stage.
>
> Begin now.

<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - Delete files from the focused tree
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A component-local key invokes the existing delete event and confirmation flow through one target rule.
<!-- STAGE 4: items -->
**Items:** #1137
<!-- STAGE 4: scope -->
**Scope:** Menu and tree key emit the same targets and event; Cancel writes nothing; protected/root targets and text fields do not trigger deletion.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 4: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md`
- `crates/ralphy-daemon/assets/ui/wb-files-menu.ts`
- `crates/ralphy-daemon/assets/ui/wb-files-delete.ts`
- `crates/ralphy-daemon/assets/ui/wb-files-mount.ts`
- `crates/ralphy-daemon/ui-tests/wb-files.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-files-rows.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-delete.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-files-delete.test.mjs`
- `crates/ralphy-daemon/ui-tests/index.mjs`
- `changelog.d/ade-fixes-1132-1137.md`

<!-- STAGE 4: order -->
**Order of operations:**
1. Before code, add the shortcut row to docs/DESIGN-SYSTEM.md: Delete the selected rows; Delete (Cmd+Backspace on macOS); Files tree. Check its Conflicts section. This is a key inside a component, not a document-level command.
2. Extract the target calculation and delete-event emission from wb-files-menu.ts into wb-files-delete.ts. Menu and key must call the same action. Keep the selected-folder-covers-descendants behavior of getSelectedNodes(true): a selected clicked/focused row addresses the selection, an unselected row addresses only itself.
3. Put the root/protected-directory refusal in that shared action, and make the menu use it too. The current deleteRow has no protected-path filter: do not reproduce that omission. Refuse an entire target set containing the root, .git, .ralphy or their children, using underProtectedDir for spelling/case rules. A refused shortcut emits no delete event. Do not alter the daemon's confinement or protected-directory enforcement.
4. Wire a small delete key handler into the existing Wunderbaum keydown chain, before ordinary selection handling. Accept plain Delete, and Meta+Backspace on macOS only. Reject unrelated modifier combinations, editable inputs, textareas, contenteditable targets, and rename/search fields. Return false only for a handled tree action; preserve F2, Alt+Enter, Escape and default text editing.
5. Drive the actual mounted keydown callback and menu action against the same selected/focused rows, then the real deleteEntries confirmation flow. Verify two targets, an unselected focused row, selected folder/child, root/protected targets, macOS chord, non-macOS Meta+Backspace, rename/search fields, Confirm and Cancel. Prove parity red alone by disconnecting the key from the shared action. Reuse existing owner tests when they already detect the mutation.
6. Extend the track fragment with the keyboard-delete capability. This new capability makes the final fragment kind feature; keep the combined prose within 140 characters.
7. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 4: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-4.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** Menu and tree key emit the same targets and event; Cancel writes nothing; protected/root targets and text fields do not trigger deletion.

<!-- STAGE 4: manual -->
**Manual verification (if any):** Use scratch files only: select two rows, press Delete, cancel and compare the files; repeat and confirm both are deleted. Verify ordinary character deletion in rename/search fields, and that a console/editor keeps its Delete key. Check Cmd+Backspace in a macOS browser before release, or record that platform check as pending rather than claiming it passed.

<!-- STAGE 4: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-4-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 4: handoff -->
**Hand-off prompt for Stage 4:**
> You are executing Stage 4 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 4 -->` and `<!-- END STAGE 4 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: Stages 1..3 committed (confirm with `git log --oneline -3`).
> Prior stages' work is reflected in: (1) the actual code state — run
> `git log --oneline -3` and `git diff HEAD~3 HEAD --stat` if you need
> to see what changed; (2) `## Critical files` in the plan (cross-stage index);
> (3) prior stage reports under `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-K-report.md` if you
> need detail on a specific surprise or deviation. Do NOT read other stages'
> BEGIN/END blocks for prior context — git is the source of truth.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 4 only - Delete files from the focused tree. Items: #1137.
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. One commit per stage.
>
> Begin now.

<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - Serve live sessions under the current project key
<!-- STAGE 5: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** Canonical keys affect local-versus-peer routing and a destructive worktree guard; equal numeric session IDs must never change ownership.
<!-- STAGE 5: items -->
**Items:** #1135 (daemon replies, routing and attention)
<!-- STAGE 5: scope -->
**Scope:** Sessions and attention expose canonical keys; close/reattach accept both keys; peer-id collisions remain isolated; the worktree guard still sees live consoles.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 5: files -->
**Files:**
- `docs/plans/ade-fixes-and-lint-pins-1132-1137.md`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-5.py`
- `crates/ralphy-daemon/src/routes/api_peer.rs`
- `docs/adr/0036-workbench-daemon-integration-protocol.md`
- `docs/ARCHITECTURE.md`
- `crates/ralphy-daemon/src/rekey.rs`
- `crates/ralphy-daemon/src/rekey/tests.rs`
- `crates/ralphy-daemon/src/routes/api_desk.rs`
- `crates/ralphy-daemon/src/routes/api_sessions.rs`
- `crates/ralphy-daemon/src/routes/api_sessions/tests.rs`
- `crates/ralphy-daemon/src/routes/ws_session.rs`
- `crates/ralphy-daemon/src/mux/socket/tests.rs`
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs`
- `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs`
- `crates/ralphy-daemon/src/routes/ws_session/reattach.rs`
- `crates/ralphy-daemon/src/routes/ws_session/tests.rs`
- `crates/ralphy-daemon/src/routes/api_attention.rs`
- `crates/ralphy-daemon/src/routes/api_attention/tests.rs`
- `crates/ralphy-daemon/src/attention/tick.rs`
- `crates/ralphy-daemon/src/attention/tick/tests.rs`
- `crates/ralphy-daemon/src/routes/ws_command.rs`
- `crates/ralphy-daemon/src/routes/ws_command/oneshot.rs`
- `crates/ralphy-daemon/src/routes/ws_command/oneshot/collect.rs`
- `crates/ralphy-daemon/src/routes/ws_command/tests.rs`
- `crates/ralphy-daemon/tests/sessions/console_reattach.rs`
- `crates/ralphy-daemon/src/tests/peer_session_query.rs`
- `crates/ralphy-daemon/tests/command_worktree_remove.rs`
- `changelog.d/ade-fixes-1132-1137.md`

Execution amendment approved by the user on 2026-12-03: include the peer
command caller and synchronize this plan and the Stage 5 verifier. These
parent-prepared support changes belong in the Stage 5 commit. The incomplete
stop report is replaced with the completed report after checks pass.

<!-- STAGE 5: order -->
**Order of operations:**
1. Before code, amend ADR-0036's 2026-09-16 and 2026-10-15 accepted live-console transient: stored launch identity may remain immutable, but replies and key comparisons follow the registry's persisted aliases. Keep the registry as the only rename owner. Describe local, peer and cold-cache behavior. Read ADR-0072 and ARCHITECTURE sections 6/7 before routing changes.
2. Reuse api_desk::former_slug_aliases, which already combines RegistryStore::former_slug_map with peer_slug_aliases/peer_former_slug_map. Add a small pure canonical-key helper in rekey.rs, reusing it for desk/session/attention comparisons. No new long-lived alias map. Do not rename the existing builder or change any public crate import path. A registry exact key wins; do not let an alias steal an existing canonical entry. Keep unreadable-registry logging and the existing cold-peer-cache fallback.
3. Supply registry path and peer cache from RouterShared to the session handlers. Canonicalize local rows before the local=1 return, then peer-prefixed rows using the peer's aliases after relaying. Apply the map once per read, not per row. Preserve HostedSessionInfo fields and peer protocol version; this changes values under an existing contract, not its wire shape.
4. Add the existing peer cache to SessionHost and forward it from SessionHost::of without changing the public router API. Update the complete SessionHost construction/destructure inventory below. Compare canonical request and stored session keys for close and Open::new locally_owned selection, while retaining numeric id plus daemon/repo ownership checks. Exercise old/new keys, peers with the same numeric id and locally hosted free consoles referring to a peer project. Never decide ownership from numeric id alone. Reattach/watch/takeover must keep the existing session, PTY, name, record and checkout.
5. Canonicalize console attention requests through the same aliases for local and federated API reads and the attention tick's Telegram input. Keep attention request ids and dismissal semantics unchanged. Seen::changed currently compares only id/detail: make a changed canonical repo observable so a rename produces attention.dirty when needed. Do not rewrite run history or report identities.
6. Keep the existing worktree.remove live-console refusal effective under either key. Thread the existing registry-derived aliases through OneshotRepo and canonicalize the comparison at the guard, keeping SessionManager::console_in's public signature intact. Its existing callers stay compatible. Add only the data needed by this real second caller; no new manager-wide registry dependency.
7. Add route-level regression coverage with a Rust helper child: create a live session under path-*, persist a registry rekey, then read sessions, attention and exercise close/reattach under each key without restart. Include a peer numeric-id collision and an unrelated repo control. Extend existing integration owners; add the declared sibling test files only when file limits require a split, with mod wiring in the parent. Prove every new test red alone using the individual projection/comparison it owns; a compile failure does not count.
8. Update the fact index for canonical session/attention keys and extend the track fragment. Stage 6 completes the automatic read trigger and live-page behavior; this stage alone does not close #1135.
9. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 5: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-5.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** Sessions and attention expose canonical keys; close/reattach accept both keys; peer-id collisions remain isolated; the worktree guard still sees live consoles.

<!-- STAGE 5: manual -->
**Manual verification (if any):** No operator-daemon restart. Use a scratch store and the helper child. Preserve evidence of one live session id across rekey, listing, watch/reattach and close, for current and former keys.

<!-- STAGE 5: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-5-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 5: handoff -->
**Hand-off prompt for Stage 5:**
> You are executing Stage 5 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 5 -->` and `<!-- END STAGE 5 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: Stages 1..4 committed (confirm with `git log --oneline -4`).
> Prior stages' work is reflected in: (1) the actual code state — run
> `git log --oneline -4` and `git diff HEAD~4 HEAD --stat` if you need
> to see what changed; (2) `## Critical files` in the plan (cross-stage index);
> (3) prior stage reports under `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-K-report.md` if you
> need detail on a specific surprise or deviation. Do NOT read other stages'
> BEGIN/END blocks for prior context — git is the source of truth.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 5 only - Serve live sessions under the current project key. Items: #1135 (daemon replies, routing and attention).
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. One commit per stage.
>
> Begin now.

<!-- END STAGE 5 -->
---

<!-- BEGIN STAGE 6 -->
## Stage 6 - Follow project rekeys in the live ADE
<!-- STAGE 6: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 6: tier-rationale -->
**Tier rationale:** The existing two-second store observation must trigger a read without polling git; live windows must follow daemon-owned keys without being recreated.
<!-- STAGE 6: items -->
**Items:** #1135 (read trigger and live page)
<!-- STAGE 6: scope -->
**Scope:** A gained origin causes the existing repos.dirty/read/heal path; an open console follows its canonical project without restart or duplicate records; peers retain their own identity.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 6: files -->
**Files:**
- `docs/adr/0036-workbench-daemon-integration-protocol.md`
- `docs/ARCHITECTURE.md`
- `crates/ralphy-daemon/src/routes/presence.rs`
- `crates/ralphy-daemon/src/routes/presence/tests.rs`
- `crates/ralphy-daemon/src/routes/presence/repo_stamps.rs`
- `crates/ralphy-daemon/assets/ui/wb-console-feeds.ts`
- `crates/ralphy-daemon/assets/ui/wb-projects-store.ts`
- `crates/ralphy-daemon/assets/ui/wb-projects-fleet.ts`
- `crates/ralphy-daemon/assets/ui/wb-projects-rekey.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-session.ts`
- `crates/ralphy-daemon/ui-tests/wb-console-feeds.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-projects-store.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-projects-rekey.test.mjs`
- `crates/ralphy-daemon/ui-tests/index.mjs`
- `crates/ralphy-daemon/tests/repos_rekey.rs`
- `tests/browser/console/wb_project_rekey.py`
- `changelog.d/ade-fixes-1132-1137.md`

<!-- STAGE 6: order -->
**Order of operations:**
1. Read the existing watch_stores and stamp_stores. The measured cause is concrete: only repos.toml and peer-directory metadata are stamped; adding origin modifies Git config and need not change either. Amend ADR-0036 and ARCHITECTURE section 7 to include the Git-config invalidation trigger before code.
2. Extend the existing two-second blocking stamp observation for hash-keyed registered roots only. Use ralphy_git_read::git_dir and common_dir to locate their config, including linked worktrees and .git pointer files. Observe metadata with store_stamp; do not spawn git on every tick, add another timer, scan arbitrary folders or heal from the watcher. A changed config stamp emits the existing Repos push; the resulting /api/repos read remains the sole self-heal trigger. A newly observed config for an existing hash entry must count as an invalidation, including a config created after a failed/missing first read. Ordinary unchanged stores must stay quiet.
3. Keep blocking I/O outside the async reactor and stop with the existing shutdown signal. Hash entries disappear from the stamp set after rekey, and bounded memo behavior remains in rekey::HealMemo. Include disappearance, registry changes, config replacement and a non-hash control in the stamp test. Keep this logic in the declared repo_stamps sibling if the source limit requires it.
4. On the canonical session feed, match each live window by its existing host daemon id plus session id; use record id as an additional control where present. A bare numeric id is insufficient. Update that same window's repo from the authoritative row before sessionRowFor compares its old ref. Redraw its title/tooltip and let menus/counts read the new key. Do not recreate the terminal, lose scroll text, rename the operator's console, respawn, or create another desk record. An unknown/ambiguous daemon must not be guessed.
5. Follow the local open project through openAfterRead as today. Make peer project selection follow the peer's existing rename facts or the identified canonical session row, retaining its daemon prefix. The projects store stays the owner of openSlug and liveSessions. Do not add a browser rename registry. Ensure the async fleet and session reads cannot leave the live dot/list joined under two keys; share the canonical project names after the final rows are known.
6. Test the production stamp-to-Repos decision and the actual feeds/store methods, with same-id sessions on two daemons. Add an end-to-end browser script at the declared path against a scratch daemon: open a remoteless project console, add origin locally (no push or remote creation), wait for the existing push/read path, then assert canonical header, project console list, live count and unchanged session/record identities without reload. Read TESTING-TRAPS before the browser test. No source-text pin substitutes for the watch/read behavior.
7. Observe each added test red alone by removing its owner trigger or live-window update. Record the exact event path, timing and any measured limitation in the stage report. Complete #1135's acceptance audit, and extend the existing track fragment only if its capability sentence needs adjustment.
8. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 6: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-6.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** A gained origin causes the existing repos.dirty/read/heal path; an open console follows its canonical project without restart or duplicate records; peers retain their own identity.

<!-- STAGE 6: manual -->
**Manual verification (if any):** Run the browser regression with an isolated daemon, scratch registry and separate port; add a local origin URL without publishing anything. Wait on named conditions with bounded timeouts. A hidden/reconnected tab must also follow on its existing read trigger. Report the macOS/Linux release-test requirement if those platform checks have not run.

<!-- STAGE 6: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-6-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 6: handoff -->
**Hand-off prompt for Stage 6:**
> You are executing Stage 6 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 6 -->` and `<!-- END STAGE 6 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: Stages 1..5 committed (confirm with `git log --oneline -5`).
> Prior stages' work is reflected in: (1) the actual code state — run
> `git log --oneline -5` and `git diff HEAD~5 HEAD --stat` if you need
> to see what changed; (2) `## Critical files` in the plan (cross-stage index);
> (3) prior stage reports under `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-K-report.md` if you
> need detail on a specific surprise or deviation. Do NOT read other stages'
> BEGIN/END blocks for prior context — git is the source of truth.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 6 only - Follow project rekeys in the live ADE. Items: #1135 (read trigger and live page).
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. One commit per stage.
>
> Begin now.

<!-- END STAGE 6 -->
---

<!-- BEGIN STAGE 7 -->
## Stage 7 - Update the lint tool pins and verify formatter changes
<!-- STAGE 7: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 7: tier-rationale -->
**Tier rationale:** Five tool updates require release-note research, checksum parity, rule comparison and separation of formatting changes from tool configuration.
<!-- STAGE 7: items -->
**Items:** #1132
<!-- STAGE 7: scope -->
**Scope:** Every active occurrence uses the five target versions; artifact checksums match; pin ratchets and the complete gate pass; any formatting delta has a separate pure-format commit.
**Scope discipline:** stay within the declared file list; if the stage requires
touching files outside it, STOP and report instead of silently expanding.

<!-- STAGE 7: files -->
**Files:**
- `docs/plans/ade-fixes-and-lint-pins-1132-1137.md`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-7.py`
- `crates/ralphy-daemon/assets/ui/wb-console-terminal-link.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-dormancy.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts`
- `rust-toolchain.toml`
- `.github/workflows/ci.yml`
- `.github/workflows/release.yml`
- `.github/workflows/capabilities.yml`
- `.github/workflows/refresh-seed.yml`
- `.github/workflows/security.yml`
- `crates/xtask/src/gate/steps.rs`
- `crates/xtask/tests/ratchets/tool_pins.rs`
- `docs/lint/pins.txt`
- `docs/lint/gate.py`
- `docs/lint/lint-transition.md`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-tool-research.md`
- `crates/ralphy-daemon/assets/ui/*.ts`
- `changelog.d/ade-fixes-1132-1137.md`

Execution amendment approved by the user on 2026-12-03: the three explicitly
named console TypeScript files also permit cleanup of the existing
`void unreachable` exhaustiveness guards reported by the upgraded tsgolint.
Keep the `never` compile check. The wildcard remains formatter-only. Include
these parent-prepared plan and verifier updates in the Stage 7 commit.

<!-- STAGE 7: order -->
**Order of operations:**
1. Read docs/BUILDING.md, ci.yml, the test jobs of release.yml, steps.rs, tool_pins.rs and docs/lint/scripts/drift.py. Use the issue's concrete target versions: Rust 1.100.1, oxlint 1.96.0, oxlint-tsgolint 7.0.2009, oxfmt 0.81.0 and html-validate 11.24.0. Verify that those artifacts still exist; do not silently expand to every newly published version.
2. Write the declared tool-research note with primary-source links, the date, old/new rule-list comparisons and formatting impact. Capture Rust/Clippy rule lists for both toolchains and oxlint --rules --format json for both versions, run drift.py diff with the matching clippy/oxlint reader, then check the existing configs against the new lists. Read tsgolint changes and the [HTML Validate release](https://github.com/html-validate/html-validate/releases/tag/v11.24.0). Compare the [oxlint release](https://github.com/oxc-project/oxc/releases/tag/oxlint_v1.96.0) to the measured rule lists. The [oxfmt 0.81 release notes](https://github.com/oxc-project/oxc/releases/tag/oxfmt_v0.81.0) identify breaking changes for Angular, TOML and extensionless README parsing, plus formatter/comment fixes; the gate targets TypeScript, so prove impact with the actual configured target rather than assuming the bump is harmless. Do not turn on unrelated new lint policies or change debt baselines.
3. Change every exact pin occurrence found by `rg --hidden`, including the five workflows' Rust toolchains, rust-toolchain.toml, ci.yml versions/checksums, steps.rs arguments, tool_pins.rs, docs/lint/gate.py and the oxlint command in lint-transition.md. Recompute SHA-256 for the exact artifacts fetched by the existing scripts: GitHub Linux release archives for oxlint/oxfmt and the npm @oxlint-tsgolint/linux-x64 tarball for tsgolint. Record source URL and digest in research; do not reuse the former digest or change download recipes gratuitously.
4. Update pins.txt's As of date only after checking the listed tools. Run drift.py age and explain any remaining current drift in the research note; the command is a research signal, not proof that every version in the issue has been adopted. Restrict this delivery to the five named upgrades. Run the existing tool-pin ratchets to prove CI, the local gate and the record agree.
5. Run the exact oxfmt gate command without --check on its current configured `assets/ui/*.ts` target. Inspect every changed file for formatting-only edits, and collect its explicit path in the report. The wildcard in this stage's file list authorizes only those formatter-produced changes, never behavior edits. Apply the approved exhaustiveness-guard cleanup in the three explicit console files. If a new tool reports another semantic problem outside this stage's explicit files, stop and report rather than expanding scope or weakening a rule.
6. Run the complete gate on the final working state. A formatter-only delta needs its own pure-format commit, per docs/BUILDING.md: after all checks pass, commit only the explicitly enumerated formatted files first, then commit pin/research/report changes. If there is no formatter delta, make only the pin/report commit. This is the documented exception to one commit per stage. Audit the complete range from this stage's recorded start SHA, not just HEAD~1. Include both SHAs in the parent mapping. Never mix formatting with behavior work.
7. Keep the track fragment valid; record the build/tool update in the research/report rather than adding release prose about internal tooling. No workflow dispatch, release, branch, push, PR or operator-daemon update is authorized by this plan.
8. Gates pass -> write the post-stage report -> stage code files AND the
   report file together -> commit. (The declared split/formatter commit exceptions apply; the final stage commit contains its report.)

<!-- STAGE 7: verification -->
**Verification:** Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-7.py` before committing. It runs the declared focused suite(s) and the fast gate; Stages 5-6 also run the Windows workspace suite and doctests. Stage 7 runs only the full gate, which already includes those workspace tests and doctests. Every command must exit 0. Run newly added focused test files alone too, then the complete UI suite from the gate. The parent runs its `--audit START_SHA --head END_SHA` mode after commit(s).

**Acceptance:** Every active occurrence uses the five target versions; artifact checksums match; pin ratchets and the complete gate pass; any formatting delta has a separate pure-format commit.

<!-- STAGE 7: manual -->
**Manual verification (if any):** No manual product check. Validate Linux artifact checksums from the actual downloaded archive/tarball and record rule-list/formatting evidence. CI/release workflow runs must be reported with their real status; do not invent remote results.

<!-- STAGE 7: report -->
**Post-stage report:** write `C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-7-report.md`. Copy `docs/plans/_report-template.md` as the starting structure; leave the `Commit:` slot as `_filled by parent_` — the End-to-end summary table is the canonical source for that mapping.

<!-- STAGE 7: handoff -->
**Hand-off prompt for Stage 7:**
> You are executing Stage 7 of ADE fixes and lint tool updates at C:/Dev/ralphy/docs/plans/ade-fixes-and-lint-pins-1132-1137.md.
> From that plan file, read ONLY: (a) `## Execution model`, (b) `## Execution policy`,
> (c) `## Hand-off conventions`, (d) `## Global conventions`, (e) `## Critical files`,
> and (f) your own stage block between `<!-- BEGIN STAGE 7 -->` and `<!-- END STAGE 7 -->`.
> Do NOT read other stages' blocks — they are not your context. Then read
> C:/Dev/ralphy/AGENTS.md for repo-wide rules. Your authoritative spec is the stage block.
>
> Repo root: C:/Dev/ralphy
> Branch: main (the existing branch)
> Platform: Windows PowerShell; verification scripts are cross-platform  (use native shell syntax)
>
> Status: Stages 1..6 committed (confirm with `git log --oneline -6`).
> Prior stages' work is reflected in: (1) the actual code state — run
> `git log --oneline -6` and `git diff HEAD~6 HEAD --stat` if you need
> to see what changed; (2) `## Critical files` in the plan (cross-stage index);
> (3) prior stage reports under `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-K-report.md` if you
> need detail on a specific surprise or deviation. Do NOT read other stages'
> BEGIN/END blocks for prior context — git is the source of truth.
>
> Line-number hints in the plan may be stale after prior stages; grep for symbols.
>
> Your scope: Stage 7 only - Update the lint tool pins and verify formatter changes. Items: #1132.
>
> Spec is your stage block (Files, Order of operations, Verification, Report
> path). Gates/invariants/commit style: `## Global conventions`. Working-tree
> policy: `## Execution policy`. Authorization/scope/failure/return-to-parent:
> `## Hand-off conventions`.
>
> Commit step: after gates pass, copy `docs/plans/_report-template.md` to the
> report path declared in your stage block (leave the `Commit:` slot as
> `_filled by parent_`), then stage code files AND the report together by
> explicit path and commit with the
> `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer. The Stage 7 formatter-only commit exception applies.
>
> Begin now.

<!-- END STAGE 7 -->
---

<!-- BEGIN STAGE 8 -->
## Stage 8 - Identify the daemon that hosts a session
**Tier:** critical
**Effort:** extended
**Items:** #1135; High ownership finding in reviewer_001.

The user approved the hosting-daemon contract, client/routing updates and
collision regression after reviewer_001. This is an authorized follow-up stage,
not another automatic fix round. Preserve reviewer_001 as immutable evidence.
The seven original stage commits and the selection fix remain complete.

**Files:**
- `crates/xtask/tests/ratchets/failure_free_text.rs`
- `crates/ralphy-daemon/src/tests/console_records.rs`
- `crates/ralphy-daemon/tests/fleet_session/fleet_console.rs`
- `crates/ralphy-daemon/src/tests/peer_session_query.rs`
- `docs/adr/0036-workbench-daemon-integration-protocol.md`
- `docs/ARCHITECTURE.md`
- `crates/ralphy-daemon/src/routes.rs`
- `crates/ralphy-daemon/src/routes/api_sessions.rs`
- `crates/ralphy-daemon/src/routes/api_sessions/tests.rs`
- `crates/ralphy-daemon/src/routes/session_target.rs`
- `crates/ralphy-daemon/src/routes/session_target/tests.rs`
- `crates/ralphy-daemon/src/routes/ws_session.rs`
- `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs`
- `crates/ralphy-daemon/src/routes/ws_session/upgrade/tests.rs`
- `crates/ralphy-daemon/src/routes/ws_session/relay.rs`
- `crates/ralphy-daemon/src/routes/ws_session/reattach.rs`
- `crates/ralphy-daemon/src/routes/ws_session/tests.rs`
- `crates/ralphy-daemon/tests/sessions/main.rs`
- `crates/ralphy-daemon/tests/sessions/console_reattach.rs`
- `crates/ralphy-daemon/tests/sessions/host_routing.rs`
- `crates/ralphy-daemon/assets/ui/wb-session-route.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-terminal-link.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-terminal.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-dormancy.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-checkout.ts`
- `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts`
- `crates/ralphy-daemon/assets/ui/wb-desk-detach.ts`
- `crates/ralphy-daemon/ui-tests/wb-session-route.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-terminal-channel.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-terminal.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-terminal-fixture.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-dormancy.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-checkout.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-desk.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs`
- `changelog.d/ade-fixes-1132-1137.md`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137.md`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-8.py`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-e2e.py`

Inventory correction: the existing peer query fixture, already in the original
Stage 5 inventory, is included for the newly added SessionQuery field. This is
required fallout of the user-approved contract and regression changes. The
existing console wiring pins and fleet free-console owner are included for
the same reason: carry their already-known daemon through the changed request
contract and keep their ownership assertions.

The shared unknown-session response removes two duplicate free-text sites.
Its ratchet count is part of this change under AGENTS.md: lower the existing
count to the measured total, never grow it or reintroduce duplicate sites.

The stage's own report is also allowed. Optional sibling modules and tests are
only for a shared rule with two real callers or a required size split.

**Contract:**
- Add the optional `daemon` destination to close and id-based console opens,
  using the existing `daemon` request vocabulary. The authoritative value is
  the session row/announcement's `daemon_id`, never the project prefix.
- An explicit destination selects only that daemon. Validate the id and any
  supplied project against the selected host, with the existing canonical
  alias rule. Unknown or unavailable destinations must not fall back locally.
- Preserve legacy unambiguous requests. A hostless peer-project request with a
  matching locally hosted session is ambiguous: refuse it rather than choosing
  a host. Hostless local requests remain local. Define and test anonymous-local
  identity and absent/empty destination behavior before implementation.
- Peer relay must not route an explicit destination onward to another daemon.
  Use the existing peer's own prefix when forwarding the project key, so older
  receivers also resolve locally. Preserve the peer protocol version if this
  existing protocol rule suffices; otherwise stop with concrete evidence.
- The browser carries the known host through initial restore, reconnect,
  fallback watch, takeover, dormant wake, close and checkout-switch close.
  Launch requests keep their existing semantics. Do not guess an unknown host.

**Order:**
1. Read AGENTS.md, TESTING.md, ADR-0072, ADR-0036 and ARCHITECTURE sections 6/7/9.
   Amend ADR-0036 before code, including destination and legacy behavior, peer
   forwarding and the distinction between project and session host.
2. Implement the smallest shared ownership rule needed by close and reattach.
   Check every SessionQuery/closeUrl/peer_session_open caller. No new vendor
   dependency, public crate API change, alias registry or timer is allowed.
3. Extend the existing two-real-daemon helper owner so local free console and
   peer session have both the same numeric id and the same peer project key.
   Cover old/current keys, close, watch, ordinary reattach and takeover for each
   host. Check marker output and unchanged non-target sessions/records.
   Include unknown host, wrong repo, stale id and missing-host controls, and
   verify no onward relay or local fallback. Reuse existing owner tests first.
4. Test the real browser request builders and terminal/chrome entry points for
   host preservation, including restore, sleep/wake and checkout close.
5. Observe tests red alone and in applicable suites under the ownership/host
   propagation mutation; restore and run green. Record exact commit-body red
   evidence. All test code runs against scratch stores and Rust helper children.
6. Run the Stage 8 verifier. It checks focused UI, daemon tests and the full
   gate, including the Windows suite and doctests. Retain passing evidence and
   rerun only failed commands while iterating. Run build when needed.
7. Write the English Stage 8 report in UTF-8 LF, then check editorconfig after
   report creation. Commit code, approved support changes and report together
   by explicit paths on the current branch; do not push.

**Operational constraint:** Keep the operator's daemon running. Never run the
update script or stop a daemon by name. Use `CARGO_TARGET_DIR=target-host-routing`
for Cargo commands and use only owned scratch daemon handles, separate ports
and temporary stores. Any main-daemon file lock is solved with an alternate
build path, never by stopping the operator's process.

**Verification:** `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-8.py`.
Parent audit: `--audit START_SHA --head END_SHA`, same as earlier stages.
**Report:** `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-8-report.md`.
**Hand-off:** Read Execution model/policy, Hand-off and Global conventions,
Critical files, this Stage 8 block, AGENTS.md and reviewer_001. Execute only the
amended Stage 8 scope. No nested agents. On return give commit, per-file lines,
mutation/check evidence, deviations and the report path.
<!-- END STAGE 8 -->

## Reviewer gate (only if Reviewer != none)
**Tier:** critical
**Effort:** extended
After the final stage commits green:
- reviewer: light -> small subagent validates scope, diff vs. plan, gate
  results, post-stage reports, and obvious risk. Does NOT replan.
- reviewer: deep -> same plus security/perf/maintainability lens for
  stack-relevant best practices.

Reviewer returns a verdict in
`pass | pass-with-notes | fail | blocked`
plus a findings list (each: `file:line`, severity, description).
Reviewer never edits code and never replans.
Use a fresh read-only reviewer context with this plan, the complete delivery diff range, gate logs and stage reports.
Check scope, issue acceptance, cross-platform paths, canonical-key ownership, peer id collisions, safe metadata DOM and keyboard focus.
Do not invoke a slash-only reviewer skill implicitly. Reviewer and arbiter return findings only; neither edits or replans.

### Arbiter (run only if findings list is non-empty)
**Tier:** critical / **Effort:** extended
Reads the reviewer verdict + findings + diff range. For each finding,
applies this decision tree verbatim:

1. Is this a real defect? (correctness, security, contract, data integrity)
   - No  -> classify `nice-to-have`.
   - Yes -> step 2.
2. Is the fix mechanical (one obvious right answer, no design choice)
   AND fully inside the plan's declared file list?
   - Yes -> classify `must-fix`.
   - No  -> classify `human-judgment`.

Arbiter records both answers per finding in the output md (auditable).
Arbiter does NOT edit code and does NOT replan.

### Fix round (run only if any `must-fix` exists; HARD MAX = 1 round)
**Tier:** standard / **Effort:** standard
Fix-subagent receives only the `must-fix` items + their target files.
- Applies fixes within those files only.
- For each item: writes a `fix note` -- what changed, line(s), and one
  sentence linking the change to the original finding.
- If a `must-fix` proves to require out-of-scope work or a design choice,
  reclassify it as `human-judgment` and skip it. Do NOT block sibling fixes.
After the round: re-run every declared gate (build/lint/test/etc.). Gate
failure does NOT trigger another fix round -- the failure goes into the
pending list and the verdict degrades.

### Re-review (conditional)
Run a second reviewer pass (same level: light/deep) only if EITHER:
- Stage 5 routing/guard code was changed by the fix round, OR
- The fix round modified files outside the declared scope of the
  originating `must-fix` finding (scope-creep signal).

Any *new* finding from re-review goes straight to the pending list of the
next sequence file. Re-review does NOT trigger another fix round.

### Output file (always written when this gate runs)
Path: `docs/plans/reports/ade-fixes-and-lint-pins-1132-1137_reviewer_<seq>.md`
- `<seq>` is a zero-padded 3-digit counter starting at `001`, incremented
  for each run of this gate against the same plan.
- Each sequence file is **immutable** once written. Re-runs produce a
  new file, never overwrite.

Top of file: final verdict in
`pass | pass-with-notes | pass-with-fixes | pass-with-pending | fail | blocked`

Body sections (in order):
- `## Reviewer verdict` -- raw reviewer output, verbatim.
- `## Arbiter classification` -- table per finding: `file:line`, severity,
  class (must-fix / nice-to-have / human-judgment), decision-tree answers
  (defect? yes/no -- mechanical+in-scope? yes/no), 1-line reason.
- `## Fixes applied` -- one entry per `must-fix` corrected, with the fix
  note (what changed, lines, link to finding).
- `## Pending` -- every `human-judgment` finding + every `must-fix`
  reclassified to `human-judgment` during the fix round + any new finding
  from re-review. Each entry:
  - `file:line`
  - reviewer's original finding (short quote)
  - arbiter's reason for human classification
  - suggested action (may be "decide whether to address")

Verdict mapping:
- `pass` / `pass-with-notes` -- reviewer's original verdict, no findings
  needed fixing.
- `pass-with-fixes` -- all `must-fix` corrected, no pending items.
- `pass-with-pending` -- corrections completed (or none needed), but
  `Pending` section is non-empty.
- `fail` / `blocked` -- a blocking finding remains unresolved, OR gates
  failed after the fix round. Parent stops the plan and surfaces the md
  file path to the user.

## Critical files (cross-stage index)
| File | Stage | Responsibility |
| --- | --- | --- |
| `crates/ralphy-daemon/assets/ui/wb-console-tabs.ts` | 1 | Menu placement and actual menu measurement |
| `crates/ralphy-daemon/assets/ui/wb-projects-store.ts` | 2, 6 | Single owner of project/read/session state |
| `crates/ralphy-daemon/assets/ui/wb-projects-fleet.ts` | 2, 6 | Fleet read errors and peer project rows |
| `crates/ralphy-daemon/assets/ui/wb-notes-header.ts` | 3 (read only) | Existing front-matter delimiter rule |
| `crates/ralphy-daemon/assets/ui/wb-viewer-render.ts` | 3 | Only the rendered Markdown projection changes |
| `crates/ralphy-daemon/assets/ui/wb-files-menu.ts` | 4 | Existing delete target/event rule |
| `crates/ralphy-daemon/assets/ui/wb-files-mount.ts` | 4 | Tree-local keydown chain |
| `crates/ralphy-daemon/src/rekey.rs` | 5 | Pure normalization of persisted registry aliases |
| `crates/ralphy-daemon/src/routes/api_sessions.rs` | 5 | Local/federated listing and close ownership |
| `crates/ralphy-daemon/src/routes/presence.rs` | 6 | Existing two-second store observation and Repos push |
| `crates/ralphy-daemon/assets/ui/wb-console-feeds.ts` | 6 | Live window facts from the canonical session feed |
| `crates/xtask/src/gate/steps.rs` | 7 | Local gate must match CI pins and checks |
| `crates/xtask/tests/ratchets/tool_pins.rs` | 7 | CI/gate/toolchain/pins parity |
| `docs/lint/pins.txt` | 7 | Five tool updates recorded after research |

All files in this index were read end-to-end during investigation. Per-stage Files blocks are the exact mutation allowlists; read-only references do not authorize edits.

### Symbol-fallout inventory

The planner searched the repository for these names. Repeat a focused search before editing; line numbers may drift.

- `hosted_session`: declaration and the mapping in routes/api_sessions.rs only. If its parameters change, update both there.
- `sessions_route`: route closure and the existing unanswered-peer unit test, all in routes/api_sessions.rs. Update all when adding registry/cache context.
- `close_session_route`: route closure in routes/api_sessions.rs. Update that caller with the same alias context.
- `attention_route`: declaration and route closure in routes/api_attention.rs. Its tests exercise the router; keep the route wiring coherent.
- `list_with`: attention/tick.rs (definition and a unit test) and routes/api_attention.rs. Preserve its existing signature or update both scoped files; tick normalization must cover Telegram as well as the API.
- `former_slug_aliases`: api_desk.rs GET/PUT, api_desk/history.rs and api_desk/tests.rs. Preserve its signature and module path, so these read-only consumers need no edit. New callers reuse this builder.
- `SessionHost`: definition and SessionHost::of constructor in routes/ws_session.rs; Open::new destructure and the unit fixture constructor in routes/ws_session/upgrade.rs; fixture constructors in mux/socket/tests.rs and mux/socket/read/tests.rs. All are in Stage 5 to forward the existing peer cache.
- `OneshotRepo`: declaration/execute_oneshot in routes/ws_command/oneshot.rs; construction in routes/ws_command.rs and routes/api_peer.rs; destructure/mutate in oneshot/collect.rs. All four files are in Stage 5. Keep SessionManager::console_in's public signature.
- `splitFrontMatter`: wb-notes-header.ts's bodyOf/fieldOf/titleFieldOf and the re-export in wb-notes-folds.ts. Preserve all current imports and behavior; the viewer adds a caller only.
- `deleteTargets`: local definition and deleteRow in wb-files-menu.ts. Both move together into the shared delete action; the menu's exported treeMenu signature stays stable.
- `createFeeds`/`ingestSessions`: wb-console.ts factory, wb-console-api.ts exported binding, wb-console-feeds.test.mjs and projectsStore.refreshLive. Preserve the exported feed signatures; update behavior inside the scoped feeds/store files.

No exported symbol removal or public crate signature change is planned. A surprise caller outside the allowlist is a scope stop, not permission for a shim.


## End-to-end verification (after final stage)
Run `python docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-e2e.py`. It runs the full local gate and checks the eight committed reports plus the completed plan. Then the parent audits each recorded start/end SHA range with `--audit START_SHA --head END_SHA` on the corresponding stage verifier. Review every issue acceptance item against its actual tests and recorded browser evidence. Do not call #1135 complete from the projection tests alone: its automatic read and unchanged console identities must be proven. Run the deep reviewer gate over the landing SHA through the final delivery SHA, excluding unrelated stashed files. If release-only macOS/Linux browser/platform evidence is pending, name the exact check and its completion condition. Return the stage/SHA/status/report table and the saved stash reference; remind the user how to restore that stash. Do not auto-restore it over delivered work.

## End-to-end summary (parent emits after final stage)
Emit the completed version of this table in the final execution response. Do not dirty the plan merely to record SHAs before a clean-tree audit. Reports and commit history remain the durable delivery evidence.

| Stage | Title | Tier | Effort | Model used | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|------------|--------|--------|
| 1 | Keep the console tab menu inside the viewport | standard | standard | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-1-report.md |
| 2 | Show each project read failure once | standard | standard | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-2-report.md |
| 3 | Render Markdown front matter as data | standard | standard | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-3-report.md |
| 4 | Delete files from the focused tree | standard | standard | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-4-report.md |
| 5 | Serve live sessions under the current project key | critical | extended | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-5-report.md |
| 6 | Follow project rekeys in the live ADE | judgment | extended | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-6-report.md |
| 7 | Update the lint tool pins and verify formatter changes | judgment | extended | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-7-report.md |
| 8 | Identify the daemon that hosts a session | critical | extended | pending | pending | not started | ade-fixes-and-lint-pins-1132-1137-stage-8-report.md |
<!-- one row per stage. `Model used` is what the executor actually selected
on its platform for the declared Tier/Effort (the executor fills this — the
plan never prescribes model names). Used post-hoc to audit whether the
platform mapping is well-calibrated. If <40% of rows are mechanical/standard,
the decomposition is suspect — too many stages classified as judgment/critical
defeats the cost-savings purpose. -->
