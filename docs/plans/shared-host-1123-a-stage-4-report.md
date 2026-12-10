# Stage 4 - The update script finds the stored port - Post-stage report

**Backlog items:** #1124
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-a.md

## Files changed
- `scripts/update-ralphy.ps1`: `Get-PortFromArgv` became `Get-DaemonPort -Argv -StoreDir`. It reads `--port`, then
  `port = <N>` in `daemon.toml`, then 7257. The one caller (main block) passes `$storeDir`.

## Gate results
Script-only change: the proof helper passes for `recorded`, `stored`, `default`; no Rust changed.

## Acceptance criteria audit
- C4.1, C4.2, C4.3: `ps-port <case> ok`.
- C4.4: no `Get-PortFromArgv` left in the script.

## Deviations from plan
None.

## Surprises / notes
None.
