# Spike: rmcp as the squad MCP server (ADR-0076 D6)

Date: 2026-12-05. Windows 11, cargo 1.100.1, cargo-deny 0.22.0.
Labels: **[M]** measured, **[I]** inferred.

## The crate

- Latest: `rmcp` 3.12.1, released 2026-12-02 **[M]**. MSRV 1.88 **[M]**.
- Licence: `Apache-2.0` in the crate metadata **[M]**. The LICENSE file says
  the project moves from MIT to Apache-2.0, so old parts stay MIT **[M]**.
  Both are in `deny.toml`.
- Activity: 25 releases from 3.0.0-beta.2 (2026-07-24) to 3.12.1, about one
  a week **[M]**. 4,195 stars, 90 open issues and PRs, last push
  2026-12-03, not archived **[M]**. Five human maintainers with 28 to 174
  commits each, in the `modelcontextprotocol` organisation **[M]**.
- Protocol versions: 2024-11-05, 2025-03-26, 2025-06-18, 2025-11-25 and
  2026-07-28 (`LATEST`) **[M]**. 2026-07-28 has no `initialize` and no
  sessions, and it requires an `Mcp-Method` header **[M]**.

## The server

A scratch binary on axum 0.8.9 and tokio 1.54.1 (the versions in Ralphy's
`Cargo.lock`). It had one `echo` tool and a hand-written `ServerHandler`
(no macros). An `axum::middleware::from_fn` layer checked
`Authorization: Bearer`.

- Features: `default-features = false`,
  `["server", "transport-streamable-http-server"]` **[M]**. It compiled on
  Windows **[M]**.
- Config: `with_legacy_session_mode(false)`, `with_json_response(true)`,
  `with_sse_keep_alive(None)`, `with_max_request_body_bytes(4096)` **[M]**.
- Python probe, stateless mode **[M]**:
  - no token or wrong token: 401;
  - `initialize` (2025-11-25), `tools/list`, `tools/call`: 200,
    `application/json`, no session id;
  - a 10 kB body: 413;
  - `tools/call` with 2026-07-28 `_meta` and `Mcp-Method`: 200 JSON.
- Session mode answers in `text/event-stream`, even with `json_response`
  set **[M]**. So plain JSON needs stateless mode.
- `allowed_hosts` defaults to loopback names (DNS rebinding guard) **[M]**.
  The daemon's other binds would need their names added **[I]**.

## Cost

Measured by adding the same dependency to `ralphy-daemon` in a copy of the
workspace (`git archive HEAD`), then comparing `Cargo.lock` with the
repo's.

- 27 new crates, and `futures-channel` moves from 0.3.32 to 0.3.34 **[M]**.
- Seven are second versions of a crate Ralphy has **[M]**: `sha2` 0.11.3,
  `digest` 0.11.3, `block-buffer` 0.12.1, `crypto-common` 0.2.2,
  `cpufeatures` 0.3.1, `rand` 0.10.4, `rand_core` 0.10.1. `rand` 0.10 is a
  third `rand` (0.8 and 0.9 are already there).
- `sha2` is not optional in rmcp; `rand` comes with `server-side-http`,
  which the HTTP server needs **[M]**. No feature choice removes them.
- Other notable new crates: `schemars` 1.2.3 and `schemars_derive` (pulled
  by `server`), `sse-stream`, `tokio-util`, `async-trait`, `chacha20`
  **[M]**.
- `cargo deny check licenses bans sources` with the repo's `deny.toml`:
  licenses ok, sources ok, bans FAILED (7 `duplicate` errors) **[M]**.
  `cargo deny check advisories`: ok **[M]**.

## Verdict against ADR-0072 (D12 and `deny.toml`)

| Rule | Result |
| --- | --- |
| Licence | pass [M] |
| Source: crates.io only | pass [M] |
| RustSec advisories | pass [M] |
| Bans: one version per crate | **fail** [M]: 7 duplicates |
| An active project | pass [M] |

`deny.toml` says the `skip` list only shrinks. Seven new skip entries would
break that rule **[M]**. The RustCrypto duplicates may go away when #443
moves Ralphy to `sha2` 0.11 **[I]**. The `rand` 0.10 duplicate has no such
plan **[I]**.

## Recommendation

**Use the hand-written fallback of D6 now:** `initialize`, `tools/list` and
`tools/call` in plain JSON on axum, stateless, with a body limit. rmcp fails
the bans rule today, and it costs 27 crates for 5 tools.

Note for the fallback: protocol 2026-07-28 drops `initialize` and reads the
version from `_meta` and the `MCP-Protocol-Version` and `Mcp-Method`
headers. The hand-written server must accept both forms, or answer one
version and let the client fall back **[I]**.

Check rmcp again after the #443 RustCrypto move and when Ralphy's `rand`
versions meet rmcp's. If it passes then, use `default-features = false`,
features `["server", "transport-streamable-http-server"]`, with
`legacy_session_mode(false)`, `json_response(true)`, `sse_keep_alive(None)`
and `max_request_body_bytes(..)`.
