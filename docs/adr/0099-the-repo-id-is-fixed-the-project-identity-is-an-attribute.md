# The repo id is fixed; the project identity is an attribute

Status: accepted
Kind: structural
Protects: integrity of change, consistency of the ADE

## Context

One string does two jobs today. The **repo registry** (`repos.toml`) is keyed
by the **project identity** of ADR-0008 D7: `owner/repo` from the forge
remote, or `path-<hash>` before a remote exists. That string is:

- the name that joins a project's data across clones, machines and people:
  the usage ledger (`ralphy-core/src/runner.rs:158`), the events sink
  (`ralphy-cli/src/run/lifecycle.rs:196`), the issue history;
- the address of one entry on one daemon: the desk records, the sessions and
  consoles, the attention list, the ADE's open project, and the repo ref
  `<daemon>/<key>` that a host uses to reach a **peer**.

The first job needs the key to change when a remote appears or is renamed.
The second job needs the key to never change. The ADR-0036 amendments of
2026-09-16 and 2026-10-15 kept one key and added a map of former keys
(`former_slugs`) that every reader of the second job must apply. Each new
place that stores a key must remember the map, and the places that forgot it
were the bugs:

- 22 commits about re-keys since 2026-09-16, in four waves (09-16, 10-15,
  11-27, 12-03). `git log -i --grep="rekey\|re-key\|former_slug"`, 2026-12-05.
- 38 files contain alias code (`former_slug`, `rekey`, `canonical_key`).
- The daemon passes the alias map as a raw `BTreeMap<String, String>` through
  about 10 signatures and builds it again at 8 call sites.

Every writer of the first job is in the CLI and computes the project identity
from git when it runs (`git::project_slug`, 14 production calls, 2026-12-05).
None of them reads the registry key. Run snapshots, the run list and the
attention tick find a run by the repo's path, not by its key
(`attention/tick.rs:58`). So the two jobs can be split with no change to the
first job.

## Decision

**D1.** Two terms, as in CONTEXT.md. The **project identity** joins data
across clones, machines and people, and it can change once. The **repo id**
names one entry of one daemon's repo registry, and it never changes while the
entry lives. A repo ref is `[<daemon>/]<repo id>`.

**D2.** A repo id is the project identity at the moment the repo is
registered. It is not changed later. An entry that exists today keeps its key
as its repo id, so no store, URL or peer reference is migrated. A repo
registered without a remote keeps `path-<hash>` as its repo id after it gains
one.

**D3.** The registry entry holds the project identity as an attribute. An
entry that has no such attribute reads it as equal to its repo id, so
`repos.toml` is not rewritten. A re-key changes only this attribute. The
ledger and the events sink still follow the new project identity
(`migrate_side_stores`, ADR-0008 D7). The registrar finds an entry by its
path, as today, and the rules of ADR-0036 (2026-09-16) on which identity wins
stay: a forge slug always wins, and a hash never displaces a forge slug.

**D4.** No code writes `former_slugs` after this change. For one release, the
daemon still reads the `former_slugs` that exist, to convert an old desk
record, an open tab's key, or the key of a peer that runs an older release.
The release after that removes the alias code: the map, its builders, and the
readers in the desk, sessions, attention and peer lookups.

**D5.** `PEER_PROTOCOL_VERSION` increases in the same change that removes the
alias code (D4). From then on, a peer that still changes its keys shows as
degraded, with a reason, instead of breaking the host's repo refs with no
message (ADR-0052 §3).

**D6.** `/api/repos` and `/api/fleet` rows gain a `project` field, the
project identity, as an additive field: the protocol version does not change.
`slug` keeps its name and means the repo id. With D5, `slug` becomes `id` and
`former_slugs` is removed.

**D7.** Spend and the Ledger select a project by its project identity, never
by a repo id. An interactive usage row (from a vendor's session store) is
given the `project` attribute of the registry entry whose path it matches,
not the entry's repo id. Usage rows from peers are matched by the same
project identity.

**D8.** No daemon code decides a fact about the project from the shape of a
repo id. A test such as `is_hash_key` is applied to the project identity.

## Consequences

This decision replaces decision 3 of the ADR-0036 amendment of 2026-09-16
(the desk routes rewrite keys through `former_slugs`) and decisions 1 to 3 of
the amendment of 2026-10-15 (a peer resolves a former key; `/api/repos`
serves `former_slugs`; the host maps a peer's rename in the desk), after the
one release of D4. The registrar and self-heal rules of 2026-09-16 (decisions
1 and 2) stay, with D3's change of what a re-key writes.

Some repo ids stay `path-<hash>` forever. A person sees the project's name,
not the repo id, so this shows only in a URL or a log line.

The ADR-0052 amendment of 2026-10-10 makes the reply shapes part of the
protocol version, so the `slug` to `id` rename waits for D5.

The first stage changes these daemon sites, found on 2026-12-05. Each one
reads the repo id where it needs the project identity:

- `usage.rs:266`: the usage scan attributes interactive rows by repo id (D7).
- `usage.rs:438` (`scope_to_project`) and `spend/rows.rs:185`, `:226`: the
  filter compares the browser's open repo id with the ledger's project
  identity (D7). Without this change, run spend disappears from Spend for a
  repo id that differs from its project identity.
- `rekey.rs:77` (`claim_candidates`): the self-heal trigger tests the repo id
  with `is_hash_key`, so it would run the registrar again after each restart
  (D8).
- `registry.rs:133` (`project_name`) and its callers in `api_read.rs`,
  `fleet.rs`, `audit/read.rs`, `ws_command/registry_verbs.rs` and
  `ws_session/agent_launch.rs`: the name of a project comes from the shape
  of the key (D8).
- `routes/presence/repo_stamps.rs:16`: the git config of a repo is watched
  while its key is a hash (D8).
- `ralphy-cli/src/daemon/register.rs`: `store.rekey` moves an entry to a new
  key; it sets the attribute instead (D3).

## Considered options

- **Keep one key and give the alias map one owner** (a `ProjectKeys` type).
  It would remove the repeated code, but every new store of a key would
  still have to apply it. The bugs came from places that forgot the map, and
  this option keeps the map.
- **A new opaque repo id** (a counter or UUID). It gives the same result as
  D2, but every desk record, session, URL and peer reference would have to
  move to the new id at once. D2 needs no move.
- **Freeze the key and drop the second job's needs entirely**, so the key is
  also the project identity and never changes. Rejected: the ledger and the
  events join a project across machines (ADR-0008 D7). A repo registered
  without a remote on Windows and with one in WSL would never join.

## Compliance

- D1: not checked by code: a naming rule, reviewed in the PR.
- D2: not checked by code: `ralphy-cli/src/daemon/register.rs` is the one
  writer of `repos.toml` keys; a second writer is reviewed in the PR.
- D3: not checked by code: behavior tests of the registrar, added in the
  first stage.
- D4: not checked by code. Since the release after 0.1.0-rc.49, only the
  start conversion of the desk (`former_slugs.rs` in the daemon) reads
  `former_slugs`, and no code writes it.
- D5: not checked by code: reviewed in the PR that removes the alias code.
- D6: not checked by code: the reply shape is pinned by the route tests.
- D7: not checked by code: needs a ledger with a project identity that
  differs from the repo id; a behavior test in the first stage.
- D8: not checked by code: the first stage changes the sites listed in
  Consequences; a new site is reviewed in the PR.
