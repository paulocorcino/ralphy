# pass-with-fixes

Two passes of a deep reviewer. First range `feat/1429-containers-live..991b3679c` (the five stages), second range `991b3679c..bb5179183` (the fixes).

## Reviewer verdict

First pass: `fail` (condensed by the parent). All 33 checks have a located assertion. Three defects were reproduced:

- F1, high, `session/manager/ephemeral.rs`: each closed shell left a task that kept a CPU core busy until the daemon stopped.
- F2, high, `containers/shell.rs`: a `wslc` shell could get no cleanup when its engine answered after the search.
- F3, medium, `wb-containers-logs.ts`: the log stayed dead after a fast restart.
- F4, low: the page's log had a limit on lines and none on bytes.
- F5, low: no test covered that the cleanup script matches its own token.

Faults: 5 injected, 4 caught, 1 survived (F5).

Second pass, after the fixes: `pass-with-notes`. Every item above is gone in the code. No path was found by which the engine's text
reaches a log, an audit line, a stored file, a bearer or a console's text.

- N1, low: the stop time of a Windows container is 30 s by default, not 10 s.
- N2, low: a failure that lasts made a full search every 5 s.
- N3, low: a log that ends again and again moved a reader who had scrolled up.
- N4, low: 4 faults injected, 4 survived. All four are gaps in the tests.

## Real Podman

Podman 3.4.4, rootless, in WSL: the list, the detail, the logs, the operations, the audit line and the daemon stop work. Ten of ten
closed shells left no process, five as root and five as another user. No hidden value was in 374 recorded answers, the debug log or
the store. One defect: a restart without a stop time kills the container at once on this version.

## Arbiter classification

The parent classified the findings. F1 to F5, N1 to N4 and the Podman restart are defects or test gaps: must-fix. N2 and N3 needed a
design choice, which the parent made: the time between two searches grows from 5 s to 60 s, and two automatic follows of a log are at
least 2 s apart and keep the place of the reader.

## Fixes applied

- `1d8c8ea74`: F1 to F5, the later tries of a cleanup, a script that fails when a tool is missing, a golden of the log end reasons.
- `6d5ecaca6`: "More detail" and "View logs" (decisions of the operator), the stop time of a Podman restart, the limit of an
  operation from the container's own stop time, a passing failure kept 5 s, an end to the cleanup tries.
- `bb5179183`: the library of `ralphy-containers` builds alone.
- `7b27e4fee`: N1 to N4, and "This container has no shell."
- `7eb84413d`: a broken link in a comment, found by the Final gates.

## Resolved by the parent

- One `wslc` shell stayed for about 30 s, once in about 70 closes, during Stage 5. F2 is the likely cause, not a proven one. The later
  tries of the cleanup cover other causes too.
- The operator decided on 2026-12-27 that an error may show the engine's own text on a click. ADR-0105 D17 records it.

## Pending

None. Known limits, with no action:

- A shell that did `setsid` and changed its user can stay after the close (ADR-0105 D15).
- More than 500 new lines between two automatic follows leave a gap in the log with no mark.
- Windows containers were not measured: no engine for them runs on this machine.
