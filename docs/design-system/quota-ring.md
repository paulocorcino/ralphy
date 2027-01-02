# Plan quota ring

Status: not built. Approved on a prototype on 2026-12-10 (#1117). The rules
for which number the ring shows are in
[ADR-0098](../adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md)
D15 to D18.

The ring shows, on an agent row of the Consoles menu, how much of the
vendor's plan is used, so the operator can pick an agent that has room.

Layer: element in a [Dropdown menu](./dropdown.md) row. Made of: an SVG
ring, a number, a `›` mark and an inline details block.

## Place

- On each agent row of the Consoles menu, after the shortcut digit
  ([Kbd hint](./kbd.md)), at the right edge of the row.
- One button `.quota-ring` holds the ring and the `›` mark. It is a sibling
  of the row's own button, never inside it: a click on the ring or the `›`
  opens the details and never opens a console. The rest of the row opens a
  console as before.
- A row with no quota (the agent reports none) has an empty slot
  `.quota-slot` of the same width, so the digits stay aligned. The plain
  console row has the same empty slot.

## The ring

- Size: 24 px, in a menu row of at least 28 px, so the rings of two rows are
  4 px apart. Stroke 2.4 px. The track is `--border`.
- The arc starts at the top and runs clockwise for the used percentage.
- The number in the center is the used percentage, with no `%`, in
  `--text`, `--font-ui`, tabular figures: 10 px for one or two digits,
  8 px for `100`.
- The `›` mark follows the ring, in `--text-muted`, `--fs-lg`. It turns
  90 degrees while the details are open.

| State | Class | Arc | Number |
| --- | --- | --- | --- |
| Used up to 79 % | `.quota-ring` | `--live` | the percentage |
| Used 80 to 99 % | `.quota-ring.is-warn` | `--warn` | the percentage |
| Used 100 % | `.quota-ring.is-spent` | `--danger`, full | `100` |
| 5-hour window full (D16) | `.quota-ring.is-full` | `--danger` | the weekly percentage |
| The vendor refuses calls | `.quota-ring.is-full` | `--danger` | the percentage the vendor gives |
| No reading that is still good | `.quota-ring.is-empty` | none (track only) | `-` in `--text-muted` |

- `.is-full` adds a clock at the bottom right corner of the ring: the icon
  `bi-clock-fill` at 9 px in `--danger`, on an 11 px `--surface` disc.
- Red always means "this agent cannot work now". Yellow warns before that.
- Hover: the button shows `--surface-hi` under the ring and the `›`, as a
  menu row does.
- Focus: the `--focus-ring` outline shows only when the focus came from
  the keyboard. A click with the pointer leaves no outline.

## The details

- `.quota-details` opens inline, under its row, inside the menu. A second
  click on the ring or the `›` closes it. The menu does not move sideways,
  and the same block works by touch on a phone.
- It is a block on `--log-bg` with a `--border` line and `--radius`,
  the full width of the menu, in `--fs-xs`. The percentage and the
  reset time do not wrap.
- One line per limit, in three columns: the name of the window
  (`Weekly`, `5 hours`) in `--text`; the used percentage in `--text`
  with `%`, right aligned; `Resets <time>` in `--text-muted`.
  A percentage of a full window is in `--danger`.
- The limits of no group come first. Each group follows, in the vendor's
  order, under a heading `.quota-group` with its name (`Opus`,
  `Gemini Models`): the whole width of the block, in `--text-muted`. The
  heading may wrap; a long group name never squeezes the three columns.
  When the reading has several groups, the heading of the ring's group is
  in `--text` and bold.
- A group whose every window has no known length has no heading: the group
  name is in the first column (`chat`, `completions`), and the ring's group
  is bold there. Anywhere else, such a window is named `Other`.
- A limit with no use, or with no true reset time, has no reset text (D18).
- When the vendor refuses calls, a line `.quota-refused` after the limits says
  `Usage limit reached`, in `--danger`, the whole width of the block.
- The last line, under a `--border` line: `Read <age> ago`, in
  `--text-muted`.
- Every fact is in the block. None is only in a tooltip (D9).

## Text

- Button title: "Plan quota". The `›` title: "Plan quota details".
- No reason for a failed read is shown on the page. The daemon log has it.
