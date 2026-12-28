# pass-with-fixes

Three deep reads: the daemon's removal code (`f320d73da..3b9d39c7f`, with the last round of phase E, `83e3c1f02..3e17fdae2`), the page
(`04614da0a`), and all fixes (`04614da0a..e32cae5d4`).

## Reviewer verdict

Daemon: `fail` (condensed by the parent).

- F1, high: Podman looks a volume up by the start of its name when the exact name is gone, so a second removal of `shop_data` removed
  `shop_data_backup` and answered 204. Seen on the real Podman 3.4.4.
- F2 to F12, medium to low: an item called kept while it was going, a WSL container with no word on `--rm`, base images of BuildKit, a
  container that another one needs, words that were not true, the audit line.
- 8 faults that no test would catch.

Page: `pass-with-notes`. 17 findings; none let the page send an item that was not ticked. 6 uncaught faults.

Fixes: `pass-with-notes`. All earlier items are gone. 7 low notes, 6 uncaught faults.

The reader of the last round of phase E found one low item (F11), fixed here.

## Arbiter classification

The parent classified all of them as defects or test gaps: must-fix.

## Fixes applied

- `c0ac7cf44`: F1 to F12 and the 8 faults.
- `d693690c3`: a Podman volume goes by its exact name, looked at right before and after the call.
- `e32cae5d4`: the 17 findings on the page and the 6 faults.
- `ff22b815b`: the 7 notes and the last 6 faults.

## Resolved by the operator

- The first fix of F1 did not offer a volume whose name is the start of another one. On 2026-12-28 the operator chose the check of the
  exact name in its place, after a look at Podman's own discussion (podman issue 23943, pull request 24027).

## Resolved by the parent

- The closing round had no review of its own: it holds the notes of the last one, each with a test seen red, and two whole runs on real
  engines.
- One container that cannot be inspected holds back the removals of its engine. Nothing else can say who uses what.

## Pending

None. Known limits, written in ADR-0105 D16:

- On Podman, a volume that goes by another hand between the check and the call can take one with a similar name along. The page tells it.
- With no creation time from the engine, a volume made again under the confirmed name is not told apart.
- One removal at a time holds inside one daemon only.
