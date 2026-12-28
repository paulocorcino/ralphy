# pass-with-fixes

Two passes of a deep reviewer: `1538858ee..0f062a4e6` (the three stages), then `0f062a4e6..83e3c1f02` (the fixes). Between them a new
test ran the whole life of a container on Docker, `wslc` and Podman through the page.

## Reviewer verdict

First pass: `fail` (condensed by the parent).

- F1, high: after a `docker commit`, the arguments of a container showed in Origin with no reveal.
- F2, medium: Origin and Network kept an old answer after the engine came back.
- F3, low to medium: raw Dockerfile lines of other builders were not masked.
- F4: 6 faults injected, 2 caught, 4 survived.
- F5 to F9, low: Open on a stopped container, a stopped container without its lines, the form of the times under a chart, reads
  without a limit, a run command that did not name its shell.

Second pass: `fail`. Every item above is gone. New:

- N1, high: a restart that is a stop and a start removed a container made with `--rm`. The fix round had made it.
- N2, medium-low: a daemon stop in the middle of a restart left the container stopped.
- N3 to N8, low, and 6 faults that no test would catch.

## The whole life of a container on real engines

The first runs found four defects that no fake engine showed. A start through the engine's API broke a `wslc` container, a port in
use was not told there, its ports were those of the VM, and a Podman restart raced on its own port. After the fixes two runs in a row
pass whole on the three engines (309/309 each), with `--rm` in them. A real database of the operator was read only: its password is
in no answer, log, audit line or stored file, and Show values gives it.

## Arbiter classification

The parent classified all of them as defects or test gaps: must-fix.

## Fixes applied

- `3f459a217`: F1 to F9 and the four faults; three tests of phases C and D now see the log lines of every thread.
- `3cb1f6520`: `wslc start`, the real ports, the Podman restart, Copy address on each port.
- `83e3c1f02`: the script of the whole life.
- `f28515e59`: N1 to N8 and the six faults. `3e17fdae2`: `--rm` in the script.

## Resolved by the parent

- The third round had no third review: the plan allows one. The two runs on real engines cover it, and the reviewer of phase F reads
  its range too.

## Pending

None. Known limits, written in ADR-0105:

- A secret typed in a `RUN` line, or used as a path or a user name, shows in Origin.
- A commit of `/bin/sh -c ...` whose image later got another command shows as a `RUN`.
- Docker's own restart removes a `--rm` container when the start inside it fails, for example on a port in use.
- `wslc` does not say which port Windows chose.
