# Stage 6 — GPU items, summary and column in the ADE — Post-stage report

**Backlog items:** #1458
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-i.md

## Files changed
- `assets/ui/wb-resources-gpu.ts` (new): pure reads of the `gpus` of a frame (`gpuLines`, `gpusOf`, `gpuAt`).
- `assets/ui/wb-resources-performance.ts`: GPU rows (`gpu:<index>` keys), chart (busy and memory share, short ranges), stats, head.
- `assets/ui/wb-machine-store.ts`: GPU rows in the load summary; exports `amountText`.
- `assets/ui/wb-resources-top.ts`, `wb-resources.part.html`: the GPU column, only when the rows carry `gpu`.
- `ui-tests/wb-resources-gpu.test.mjs` (new), `ui-tests/index.mjs`: C6.1-C6.4.
- `changelog.d/1458.md`: feature fragment.

## Gate results
Narrow checks: UI suite 2224/2224, tsc, oxlint, oxfmt, ui-copy, changelog check pass. Verify script: see stamp.

## Acceptance criteria audit
C6.1-C6.4 pass. Red: `rangesOf` offering every range to a GPU fails only C6.2.

## Deviations from plan
Consequences outside the file list, one path each:
- `crates/ralphy-daemon/assets/ui/wb-machine-reason.ts`: new; `UnknownReason`, `DASH` and `reasonText` moved out of the store (re-exported there) so the store can import the GPU module without an import cycle; `no_gpu` added.
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts`: GPU rows in the load summary; `amountText` exported.
- `crates/ralphy-daemon/assets/ui/wb-machine-wire.d.ts`: types `DetailGpu`, `gpus`, `TopRow.gpu`.
- `crates/ralphy-daemon/assets/ui/wb-resources-performance.ts`: GPU items, chart and stats (the Performance logic lives here).
- `crates/ralphy-daemon/assets/ui/wb-resources-top.ts`: the GPU column logic.
- `crates/ralphy-daemon/ui-tests/wb-resources-performance.test.mjs`: two expectations now include the GPU of the golden frame.
- `main.ts` and `harness-components.mjs` are unchanged: the GPU module is not a component.
- The manual browser check on a scratch daemon was not run.
- The gate step `editorconfig-checker` fails on `docs/plans/resources-1449-i-stage-5-report.md` (Windows-1252 encoding, from Stage 5); not touched.

## Surprises / notes
A frame with no `gpus` key shows a "GPU" row with "—" and "Not known" in the summary.
