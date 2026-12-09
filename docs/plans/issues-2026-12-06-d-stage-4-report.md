# Stage 4 — Read the user and system variables from the Windows registry — Post-stage report

**Backlog items:** #1138
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-d.md

## Files changed
- `crates/ralphy-daemon/Cargo.toml` — `Win32_System_Environment` added to the `windows-sys` features; comment extended.
- `crates/ralphy-daemon/src/shell_env.rs` — `#[cfg(windows)] mod windows;` and
  `pub use windows::{read_registry_env, EnvKeys, Hive, RegistryKey};`.
- `crates/ralphy-daemon/src/shell_env/windows.rs` (new) — `Hive`, `RegistryKey`, `EnvKeys`
  (`EnvKeys::explorer()` = HKLM Session Manager\Environment + HKCU\Environment),
  `read_registry_env(&EnvKeys) -> io::Result<Resolved>`: enumerates with `RegQueryInfoKeyW` +
  `RegEnumValueW`, keeps only `REG_SZ`/`REG_EXPAND_SZ`, expands the latter with
  `ExpandEnvironmentStringsW`, merges user over system case-insensitively, `Path` = system `;` user.
  A missing key yields no variables.
- `crates/ralphy-daemon/src/shell_env/windows/tests.rs` (new) — the three proofs on
  `HKCU\Software\RalphyTest\<pid>\<test>\{system,user}`, deleted by `Drop` (`RegDeleteTreeW`).

## Gate results
- C4.1/C4.2/C4.3 named proofs: 3 run, 3 passed.
- C4.4 verify script: PASS (Cargo.lock unchanged).
- `gate --fast`: passed, exit 0 (after clippy fixes: Option<Option> -> enum Entry, `as` -> `units()`, slice -> `get`).

## Acceptance criteria audit
- [x] C4.1 a_user_variable_reaches_the_resolved_env
- [x] C4.2 an_expand_value_is_expanded
- [x] C4.3 path_joins_the_system_and_user_values
- [x] C4.4 Cargo.lock unchanged

Red mutations:
- windows.rs `kind != REG_SZ && kind != REG_EXPAND_SZ` -> `kind != REG_EXPAND_SZ` fails C4.1 (and C4.3)
- windows.rs expand branch `if kind == REG_EXPAND_SZ` -> `if false` fails C4.2 only
- windows.rs Path join condition -> `if false` fails C4.3 only

## Deviations from plan
- The error type is `std::io::Result` (an OS status from the registry), not `ResolveError`, so
  `ResolveError` did not grow a variant. Stage 5 maps it when it wires the Windows path in.

## Decisions
- Public shape: `read_registry_env(&EnvKeys)` with `EnvKeys { system, user: RegistryKey { hive, path } }`
  and `EnvKeys::explorer()`. Rejected: two `&str` paths with fixed hives — a test could not point the
  system key at a writable HKCU scratch key without admin rights.
- `Path` join is skipped when the system `Path` is empty (user value used alone, no leading `;`).

## Surprises / notes
- Bash heredocs strip backslashes in Rust string literals; the tests file was fixed with Python.
- Nothing calls `read_registry_env` yet; Stage 5 wires it.
