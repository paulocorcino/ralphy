# pass-with-fixes

Range `441ee8823..e5ed5ec11` (the three stages); fixes in `0dcf51657` and `ae01d1b91`.

## Reviewer verdict

`pass-with-notes` (condensed by the parent). All 18 checks have a located assertion; C1.1, C1.3 and C2.5 proved only a part. No way
was found for an operation to run twice, or on the wrong daemon, engine or container, and no leak of the engine's text.

- N1, medium, reproduced, `api_containers/on_peer.rs`: a connected peer that was slow once stayed at "No answer".
- N2, medium, `on_peer.rs`, `peer/nudge.rs`: one peer could fail the list of every host.
- N3, medium, `peer/client/containers.rs`: no test reached the 55 s limit that production takes.
- N4, low: no test held the probe before a containers read.
- N5, low: a peer of another protocol version was shown as "No answer".
- N6, low: old load numbers of a lost peer could be shown as current.
- N7, low: a failed connection was reported as "result unknown".
- A shell that was not sent to a peer had no audit line.

Faults: 6 injected, 4 caught, 2 survived (N3, N4).

## Real check with a WSL peer

Two scratch daemons, on Windows and in Ubuntu-22.04, with Podman 3.4.4 and Docker Desktop 28.1.1. Logs (1,000 lines, in order, once),
operations, ten shell closes, a peer that is stopped and started again, an operation while it is stopped, and the idle cost: pass.

One defect: Docker Desktop was listed twice. It reports "Docker Desktop (containerized)" and the code compared the whole name.

## Arbiter classification

The parent classified all of them as defects or test gaps: must-fix. N1, N2 and N5 needed a design choice, which the parent made. The
page reads a slow peer again after 5, 10, 20, 40 and 60 s, one peer has 12 s in all, and a peer that answered says why it has no list.

## Fixes applied

- `0dcf51657`: N1 to N7 and the audit line of a shell that was not sent.
- `ae01d1b91`: the name of Docker Desktop. The real check ran this fix in WSL: 10 rows for 10 containers.

## Resolved by the parent

- `send` in `peer/client.rs` has one time limit for the head and the body, for every feature. The answers of a peer are small and
  come with their head; a stream of a file has its own limits.
- The new hash of `peer_reply_pin.rs` is right: the daemon of the page writes the new states, never a peer.

## Pending

None. No test shows that the joined list uses the probe without a diagnosis; the function alone is tested.
