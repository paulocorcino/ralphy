pass-with-fixes

## Reviewer verdict
First pass (deep, diff 796eca74..811349c4): pass-with-notes. Every check of both stages has a located assertion.

| Check | Evidence | Result |
|---|---|---|
| C1.1 | `crates/ralphy-daemon/tests/neighbors.rs:121-135` keys `{avatar,name,port}`, port == bound port, no login | proven |
| C1.2 | `tests/neighbors.rs:145` `NOT_FOUND` when hidden | proven |
| C1.3 | `tests/neighbors.rs:154` `listed == [("bravo", b_port)]` | proven |
| C1.4 | `tests/neighbors.rs:165` hidden neighbor not listed | proven |
| C1.5 | `tests/neighbors.rs:172-181` all five forwarded headers give an empty list | proven |
| C1.6 | `src/neighbors/tests.rs:236` `elapsed < 1s`; `:241` names | proven |
| C1.7 | `src/neighbors/tests.rs:255,258` listed at 29 s, empty at 31 s | proven |
| C1.8 | `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs` the verb toggles the marker | proven |
| C1.9 | `every_cited_route_is_served` (the two routes cited in `docs/ARCHITECTURE.md`) | proven |
| C1.10 | no "planned" neighbor row | proven |
| C2.1 | `docs/DESIGN-SYSTEM.md` "Neighbor list", commit 610c9c62 | proven |
| C2.2 | `ui-tests/wb-login-neighbors.test.mjs:309` `http://10.1.1.50:7258/` | proven |
| C2.3 | `wb-login-neighbors.test.mjs:314` `http://localhost:7258/` | proven |
| C2.4 | `wb-login-neighbors.test.mjs:321` `hasNeighbors() === false` | proven |
| C2.5 | `wb-login-neighbors.test.mjs:347` no read after login | proven |
| C2.6 | `tests/browser/security/wb_login_neighbors.py:78-89` | proven |
| C2.7 | `changelog.d/1128.md` `kind: feature` | proven |

Fault injection (first pass): F1 `is_forwarded` misses `X-Real-IP` killed; F2 hide marker ignored killed; F3 search
includes its own port **survived**; F4 `plausible()` accepts anything **survived**; F5 `location.host` for
`hostname` killed.

Security: no SSRF (target fixed at `http://127.0.0.1:{port}/api/neighbor`, ports from `PORT_RANGE`, the dialled port
replaces the reported one, 4 KiB limit); no injection into the login page (`x-text` bindings, `:href` from the page's
own `location` and a numeric port); GET only, no state change.

Findings (first pass):
1. `crates/ralphy-daemon/src/neighbors.rs:31-36,133` (medium): a reply with extra fields was accepted, against the
   plan's "exactly `{name, avatar, port}`"; the plausibility check was untested.
2. `neighbors.rs:56-64` (low-medium): the cache did not make concurrent callers share one search, against `## Swept`.
3. `crates/ralphy-daemon/src/routes.rs:250-251` (low): no test of "the search leaves out its own port".
4. `routes/guard.rs:115-125` (note): under `require-token` the guard answers 401 before the allowlist; such a daemon
   is not listed. Fits the design.
5. `neighbors.rs:140-144` (note): name and avatar may hold control or bidi characters; rendered as text only.

Re-review (deep, fix commit 0dcd5d5d): pass-with-notes. Faults re-injected (drop `deny_unknown_fields`;
`plausible()` true; lock released before the search; `ports_to_ask` keeps the bound port): all killed, each by its own
test. The lock is held at most about 300 ms (parallel asks, each in `timeout(300 ms)`), once per 30 s. Notes: the
avatar may be any 64 characters of text (rendered with `x-text`); the test helper's server tasks end with the runtime.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `neighbors.rs:31-36,133` | medium | must-fix | yes (contract) | yes | one attribute and two tests |
| `neighbors.rs:56-64` | low-medium | must-fix | yes (contract in `## Swept`) | yes | a single-flight lock |
| `routes.rs:250-251` | low | must-fix | yes (unguarded rule) | yes | a pure helper and a test |
| `routes/guard.rs:115-125` | note | nice-to-have | no | - | fits the design |
| `neighbors.rs:140-144` | note | nice-to-have | no | - | text-only rendering |

## Fixes applied
Commit 0dcd5d5d `fix(daemon): the neighbor search keeps exact replies and runs once at a time`:
- `neighbors.rs:30-36` `#[serde(deny_unknown_fields)]` on `Neighbor`; tests `a_reply_with_an_extra_field_is_skipped`,
  `a_reply_with_a_too_long_name_is_skipped`.
- `neighbors.rs:37-66` the cache is a `tokio::sync::Mutex` held across the check, the search and the store; test
  `callers_at_once_share_one_search` (5 callers, one request per port).
- `neighbors::ports_to_ask(bound_port)`, used by `routes.rs:251-252`; test
  `the_search_asks_every_port_of_the_range_but_its_own`.
Gates after the fix: Stage 1 verify green, workspace suite 4035/4035, doctests, `changelog --check`, `verify-all`.

## Resolved by the parent
None open.

## Pending
None.
