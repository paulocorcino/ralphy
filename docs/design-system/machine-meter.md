# Machine meter and load summary

Status: built for the local machine (#1452). A peer gets its meter with the
peer subscription (#1453). The approved mockup is in
[resources/](./resources/README.md): `01-header-meters.png` and
`02-summary.png`. The rules are in
[ADR-0107](../adr/0107-each-daemon-reads-its-own-machine.md) D5 and D14.

The meter shows, in the header of each machine in the Projects tree, how
busy the CPU is and how full the memory is. A click on it opens the load
summary under the header.

Layer: element in the machine header (`.env-group`), and a pattern under it
(`.machine-summary`). Made of: two bars, a button, and a panel of rows.

Code: `wb-machine-store.ts` (the Alpine store `machine`: the one `machine`
channel of the page, the entries by daemon and the open summaries),
`wb-machine-load.ts` (the levels, the texts and the rows),
`wb-machine-meter.part.html`,
`wb-machine-summary.part.html` and `styles/14-resources.css`.

## The meter

- Place: at the right of the machine header, before the state glyph of a
  peer, in `.env-marks`. A header
  whose daemon sends no reading shows no meter: a peer that is not
  connected has none.
- One button `.machine-meter` holds two bars, CPU then memory. The bars
  are `.machine-meter-bar`, 4 px wide and 10 px high, 2 px apart, on a
  `--border` track with `--radius-sm` corners. The fill
  `.machine-meter-fill` rises from the bottom to the used percentage.
- The button has no chrome. Hover shows `--surface-hi` under the bars.
  Focus shows the `--focus-ring` outline only when it came from the
  keyboard.
- It hides with the header while a project is open.

| Used          | Class         | Fill              |
| ------------- | ------------- | ----------------- |
| Under 80 %    | none          | `--text-muted`    |
| 80 to 94 %    | `.is-warn`    | `--warn`          |
| 95 % and over | `.is-high`    | `--danger`        |
| Not known     | `.is-unknown` | none (track only) |

The colors mean what they mean on the [Plan quota ring](./quota-ring.md):
red says the machine has no room now, and yellow warns before that.

## The three states of a peer header

The daemon sends one entry per peer, with a `state` word. The header
shows what the state says:

| `state`        | The header shows                                       |
| -------------- | ------------------------------------------------------ |
| `live`         | The two bars and the tooltip, as for the local machine |
| `disconnected` | The word `Disconnected` in `--text-muted`, no bar      |
| `unsupported`  | Nothing: no meter, no word, no error text              |

A peer the daemon has not read yet has no entry, and shows nothing too.
The word is `.machine-meter-off`, at the right edge in the place of the
meter. A group whose environment starts with `WSL` says
`WSL virtual machine` first in the tooltip, and in the title of the
summary head: the load is that of the virtual machine, not of Windows.

## The tooltip

The button title holds the exact numbers, in one line:
`CPU 37 % · Memory 6.0 of 16.0 GB`. Memory is in GB of 1024³ bytes, with
one decimal, as the Windows Task Manager shows it. A value that is not
known is `—`, followed by why: `Memory — · Not allowed by the system`.

## The load summary

- `.machine-summary` opens under its header, inside `.env-block`. A
  second click on the meter closes it. It hides while a project is open.
- It is a block on `--log-bg` with a `--border` line, `--radius-md`
  corners and the `--space-3` margin on each side, in `--fs-xs`.
- The head `.machine-summary-head`: the machine's name in `--text`, and
  `every 5 s` in `--text-muted` at the right.
- One row `.machine-summary-row` per value, in four columns: an
  [icon](./icon.md) `.machine-summary-icon` in `--text-muted`; the name in
  `--text-muted`; a bar `.machine-summary-bar` 4 px high on a `--border`
  track, `--radius-pill`, filled to the percentage with the levels of the
  meter; the percentage in `--text`, right aligned, tabular figures. A
  row with an amount has a second line `.machine-summary-detail` in
  `--text-muted`: `6.0 of 16.0 GB`.
- The rows, in this order: CPU (`cpu`); Memory (`memory-stick`); GPU
  (`gpu`); Swap on Linux and macOS (`arrow-left-right`); Network
  (`ethernet-port`); the disks (`hard-drive`). A row shows only
  when the daemon sends that value or says why it is not known. GPU,
  Network and the disks come with the first reading of the open summary,
  which the page asks for every 5 s.
- On Windows, Memory has a third line `.machine-summary-reserved`:
  `Reserved 33.2 of 40.5 GB`, the RAM and page file promised to programs
  (Windows calls it commit). The bar and the percentage stay those of the
  RAM. The line is `--text-muted`, `--warn` from 90 % and `--danger` from
  95 %, the limits of the memory warning (ADR-0107 D9).
- GPU is `GPU`, or `GPU 1` and `GPU 2` for two cards; the row's title is
  the name of the card. Its second line is the video memory, only for a
  GPU with 1 GB or more of its own.
- Network has no bar: the sum of every interface, as
  `↑ 4.0 KB/s · ↓ 8.0 KB/s` (sent, then received). A disk is `Disk C:`
  with its full % on the bar and `128.0 GB free` under it.
- The summary gives a disk of a Mac a short name: `Disk`, or `Startup disk`
  when the Mac has other disks, and `Disk Backup` for `/Volumes/Backup`. A name
  stops after two lines. The path is the title of the row, and the Resources
  tab shows it in full.
- In the Resources tab, a disk with no busy time (macOS) shows no `busy`, and
  its small chart shows what it reads and writes.
- Up to three disks show, in the order of the daemon. With more, the three
  fullest show, and under them a button `.machine-summary-more` with no box,
  in `--console-text`: `+5 disks`. It shows every disk in the same place, and
  then reads `Fewer disks`.
- A value that is not known shows `—` in `--text-muted` and no bar; the
  row's title says why.

## Text

| Reason (`unknown`) | Text                              |
| ------------------ | --------------------------------- |
| `not_allowed`      | Not allowed by the system         |
| `timed_out`        | The system did not answer in time |
| `not_supported`    | Not given by this system          |
| `failed`           | The read failed                   |
| `first_reading`    | Waiting for the second reading    |

- Button label: the tooltip text. The button tells whether the summary
  is open with `aria-expanded`.
