# Stage 1 — Measure what the decision left open — Post-stage report

**Backlog items:** #1432, #1435
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-a.md

## Files changed

- `docs/research/containers-spike-0105.md`: sections T6, T7 and D8, the ruled cleanup with its script, and points 7 and 8 of the
  decisions.
- `docs/research/containers-spike-0105/M-1426-results.log`: new, the raw output of the probe, in two runs.
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`: D4 and D15 rewritten to the parent's rulings, "Not measured", the
  slice order, the CLI fallback, the three ratchet exceptions, D1's spawn.

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

- C1.1: met. The first sweep after a kill had nothing to end, so the proof line comes from tunnels made to outlive their client.
- C1.2: met, with an idle time of 15 s and a cap of 2.
- C1.3 and C1.4: met with the ruled cleanup. All four cases leave 0 on both engines, and the two processes without the token
  survive in each container.
- C1.5: met.

## Deviations from plan

- The first run stopped at step 4: an exec as user 0 left the shell of a container that runs as user 1000. The parent ruled on
  D15 and D4; this run measured the ruled form.
- A fifth container measured the limit of D15. It is not one of the four cases of `RESULT shell-cleanup`.
- The probe also has the numbers of the rejected forms (user 0; user 0 with `Privileged`).

## Surprises / notes

- **The limit of D15 is silent.** For a process that left the session and changed its user, the script prints `left 0` and one
  process stays, so the console says nothing. From the script, not measured: a child of another user also stays when the shell
  itself already ended (the operator typed `exit`), because no readable token leads to its session.
- A killed daemon leaves no tunnel. The sweep of D4 is a second protection, and its marker ID must be new at each daemon start.
- `PtySession` with the program `docker` starts the shell script beside `docker.exe` and fails with OS error 193. Phase C must
  give it the resolved `docker.exe`.
- Phase C takes the cleanup script from section D8 of the research document.
