pass-with-notes

## Reviewer verdict
pass-with-notes (reviewer: light, opus). C1.1–C1.7 and C2.1–C2.4 have located assertions that target the values the
checks name. The doors hold: an opened copy lives only in memory, keyed `<copy>/<version>`, dropped after 15 minutes
unused; the three routes have an 8 KiB body limit; open and restore-entry refuse a bearer and a non-loopback plain
http request; delete refuses a bearer, checks the copy name and lists only `vaults/` with the prefix `<copy>/`. The
password is not logged, stored or echoed, and the page clears it. A restored entry is matched exactly against the
decrypted paths, an entry outside the checkout is refused, and the write goes through the existing confined restore.

Findings:
- N1 low: no test sends open or restore-entry over non-loopback plain http (C1.7 covers the bearer only).
- N2 low: no test sends a traversal `entry` through the opened-copy route.
- N3 info: `delete_route` forgets the opened versions before the storage delete; a failed delete only means opening
  the copy again.
- N4 info: Stage 2 has one real `red:` line; the other new UI tests had no production mutation.
- N5 info: the restore-entry reply echoes the client's own `entry` as `target`.

## Arbiter classification
| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| restore.rs refused_for_a_secret (N1) | low | nice-to-have | no | - | the shared check already guards the vault's password verbs |
| opened.rs restore_entry (N2) | low | nice-to-have | no | - | exact match plus the confined restore code |
| delete_route (N3) | info | nice-to-have | no | - | no data effect |
| Stage 2 red lines (N4) | info | nice-to-have | no | - | the tests assert the named values |
| reply target (N5) | info | nice-to-have | no | - | harmless |

## Fixes applied
none

## Resolved by the parent
none

## Pending
none
