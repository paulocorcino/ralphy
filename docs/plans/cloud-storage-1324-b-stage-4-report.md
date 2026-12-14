# Stage 4 — Settings: Cloud storage, connect with a code and a QR code — Post-stage report

**Backlog items:** #1327
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-b.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` (new): `cloudStorage()` (`wbCloudStorage`), `stateText`,
  `POLL_MS`, the reply types `CloudConnection`, `CloudPeer`, `CloudStorageReply`. Connect, Get a new code,
  copy-and-open, QR code via `wbQr`, a read every 5 s while this daemon or a peer waits, Disconnect with a
  confirmation, Connect with the same account on a peer.
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html`: the Cloud storage section (bindings only), placed
  before the Telegram section. The dialog has no per-section parts, so no `wb-cloud-storage.part.html`.
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: `GET /api/cloud-storage`, `POST /api/cloud-storage/connect`,
  `POST /api/cloud-storage/disconnect`.
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs` (new): C4.1–C4.6 and a markup-names pin.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports it.
- `tests/browser/cloud/wb_cloud_storage_1327.py` (new): C4.7, scratch daemon, `page.route` stubs, `window.open`
  recorder (nothing reaches an outside host).
- `docs/DESIGN-SYSTEM.md`: the Device code row and paragraph (code block and peer card).
- `changelog.d/1327.md`: `kind: feature`.

## Gate results
- `gate --fast` before the commit: the failing rows (ui-copy, oversized, ui-tests, oxfmt, ratchets, source-pins)
  were fixed, then each re-run alone green. The verify script runs the full `gate --fast` after the commit.
- `node --test crates/ralphy-daemon/ui-tests`: pass. Browser check: 9/9.

## Acceptance criteria audit
- C4.1–C4.6: pass (`node --test`, named tests).
- C4.7: `python tests/browser/cloud/wb_cloud_storage_1327.py`: 9/9 pass.
- C4.8: `cargo run -q -p xtask -- changelog --check`: pass.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-settings.ts`: the `cloud-storage` section entry (the sections are listed
  here, not in `wb-settings-dialog.ts`). 474 lines, under 500; not split.
- `crates/ralphy-daemon/assets/ui/main.ts`: registers `wbCloudStorage`.
- `crates/ralphy-daemon/assets/ui/styles/11-appended.css`: `.cloud-state`, `.cloud-wait`, `.cloud-wait-text`,
  `.cloud-code`.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `SHELL_FAMILY` lists the new module (source pin demands it).
- `docs/ui-copy-rules.json`: `Google` and `Drive` added to `proper_nouns` (the ui-copy casing check refused
  "Google Drive").
- `tests/browser/README.md`: a row for the new `cloud/` folder.

## Surprises / notes
- The Telegram markup-names test slices the part up to the Devices section, so a section placed between them
  is read as Telegram's; the Cloud storage section sits before Telegram for that reason.
- `harness.mjs` was not touched: the tests call the factory directly, not `loadComponent`.
