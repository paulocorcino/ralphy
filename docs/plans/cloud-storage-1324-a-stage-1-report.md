# Stage 1 — The port crate, its in-memory adapter and the crate rules — Post-stage report

**Backlog items:** #1326
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-a.md

## Files changed
- `Cargo.toml` — `crates/ralphy-cloud-storage` added to `members`.
- `Cargo.lock` — the new package.
- `crates/ralphy-cloud-storage/Cargo.toml` — new leaf crate (thiserror, serde, serde_json, jiff).
- `crates/ralphy-cloud-storage/src/lib.rs` — `CloudStorage` trait, `Connection`, `Object`, `StorageError`.
- `crates/ralphy-cloud-storage/src/key.rs` — `Space`, `Key` (with `Key::version`, `Key::layout`), `Meta`.
- `crates/ralphy-cloud-storage/src/memory.rs` — `InMemory`: a `Mutex` map; writes `layout.json` on the first create.
- `crates/ralphy-cloud-storage/src/contract.rs` — one `pub fn` per rule and `run_all`.
- `crates/ralphy-cloud-storage/src/tests.rs` — the contract on `InMemory`, name, overwrite and version-key tests.
- `crates/xtask/tests/crate_dependencies.rs` — three new rules in `forbidden_edges`, their rows in
  `each_forbidden_edge_is_reported`, and `only_the_storage_adapter_names_a_google_url`.

## Gate results
- C1.1–C1.4, C1.6–C1.8: nextest proofs pass; C1.5: grep finds no `overwrite|update|replace|put`.
- `cargo clippy -p ralphy-cloud-storage -p xtask --all-targets --locked -- -D warnings`: clean.
- `gate --fast` and the crate suites: run by the verify script after the commit.

## Acceptance criteria audit
- [x] The port trait matches the one-way door, with no overwrite and no conditional write.
- [x] `InMemory`: `create` refuses an existing key with `Refused`; `list` sorted by key under a prefix;
  `connect` gives `Connected { account: "memory" }` at once.
- [x] Contract: create then get; create never overwrites; list by prefix; stat of a missing key is `None`;
  delete then get is `NotFound`; `layout.json` exists after the first create; `run_all`.
- [x] Crate rules: `ralphy-cloud-storage` is a leaf; only `ralphy-cli` links a `ralphy-storage-*` crate;
  no storage adapter depends on another; the Google URL scan.

## Decisions
- **A file name may hold ASCII capitals.** Shape: directory segments and a `Space` are `[a-z0-9-]`; the last
  segment of a `Key` (before `.vault`/`.json`) is `[A-Za-z0-9-]`. Rejected: lowercase-only file names — the
  provider-layout door fixes `<utc>` as `YYYYMMDDTHHMMSSZ` and C1.4 expects `20261213T101500Z`, which a
  lowercase-only rule refuses.
- **`layout.json` is addressed as `Space::root()` + `Key::layout()`.** `Space::root()` is the `Ralphy` folder
  itself (`Space::new("")` is still refused). Rejected: a separate trait verb for the layout — the door fixes
  the eight verbs, and the contract must read `layout.json` through them.
- **`Key::version(copy: &str, utc: jiff::Timestamp, host: &str, random: u32)`**; the caller draws `random`.
  A host that maps to nothing becomes `host`. Each non-`[a-z0-9]` character of the host becomes `-`.
- **The Google scan matches `googleapis.com`.** Rejected: any `google.com` URL — the antigravity adapter's
  tests name `accounts.google.com` for that vendor's own sign-in, which is not a storage URL.
- `InMemory` starts disconnected; every object verb returns `NotConnected` until `connect`.

## Deviations from plan
- None in files. `create_never_overwrites` (C1.3) runs the contract rule of the same name, so its mutation
  (drop the existing-key check) also fails `the_contract_holds_for_the_in_memory_adapter`; no mutation can
  fail only one of them, by design of C1.3.

## Surprises / notes
- `cargo nextest --locked` refuses the new member until the lock file is written: `cargo metadata --offline`
  wrote it with no network.
