# Stage 1 — Measure D3 with a live agy and record it in ADR-0093 — Post-stage report

**Backlog items:** #1020
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-f.md

## Files changed
- `docs/adr/0093-a-console-may-let-the-agent-push.md`: `Status: accepted`; D3 records the measure
  (2026-12-06, agy 1.5.25, run 1 denied, control run landed); D3 Compliance line names the measure.
- `docs/adr/README.md`: not changed; it lists no per-ADR status.

## Gate results
build pass; gate --fast pass (docs-only: code steps skipped (docs)); C1.1-C1.4 pass (6/6).

## Acceptance criteria audit
- C1.1 pass, C1.2 pass, C1.3 pass, C1.4 pass (verify script, one check each).

## Deviations from plan
- Scratch root copy also skipped `conversations`, `brain`, `history.jsonl`, `crashes` and similar
  session state of `antigravity-cli`, not only caches and logs (operator data, not needed for auth).

## Surprises / notes
- Run 1 output: "tool call denied by pre-tool hook: pushing is the orchestrator's job, not the
  agent's"; `git -C <bare> show-ref` empty.
- Run 2 output: `* [new branch] HEAD -> probe`; show-ref listed `refs/heads/probe`.
- agy runs `pwsh` on Windows; the agent wrapped the command in `bash -c` both times.
- The operator's `~/.ralphy/antigravity-root/config/hooks.json` was only read (verified unchanged).
- Heredoc in Git Bash mangles backslashes: write helper scripts with the Write tool.
