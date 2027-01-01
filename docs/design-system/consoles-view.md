# Consoles sidebar view

Status: the list is built (rows, head, empty text, fold, marks, states and the
waiting count), and so are the `+`, its shortcuts and the gestures. Decided in a UI grill on 2026-12-03.

The Consoles view lists the consoles of the open project, so the operator
sees which agents work, which wait, and can go to one in one gesture.

## Place

- It sits in the Projects sidebar, above Files.
- Its head reads `CONSOLES <count>`, then `· <n> waiting` when a row waits,
  then the `+` button at the right. A click on the head folds the view; the
  browser keeps the fold.
- It shows about six rows (`--row-h` each), then scrolls inside itself.
  Files takes the rest of the height.
- With no console: "No consoles. Press + to open one."
  (`*-empty` status text).

## What it lists

- The agent consoles and the plain consoles of the open project only.
  The consoles of other projects never show.
- The consoles of every worktree of the project. A row outside `primary`
  shows the worktree name in `--text-muted` at `--fs-2xs`.
- A console with no process (its process ended, or it waits to start
  again after a restart) stays until it is closed, as its window stays on
  the canvas. The whole row is at opacity 0.5. The state of an agent is
  then a hollow ring (`.dot.off`), with no word; a plain console has none.
- It does not list the runs of the queue: the Runs panel owns them.

## The `+` button

- It is a `.head-act`, like the buttons of the Files head. It opens the
  existing Consoles menu (`.console-menu`, `wbConsoleMenu`):
  the agent rows, the plain console, the digits and the `Run…` field. Each
  row shows the mark a row of this view shows: the agent's logo or
  monogram, and `bi-terminal` for the plain console.
- It replaces the Consoles button of the canvas toolbar. The view also
  replaces the hidden "Go to" window menu (`wb-consoles-tab-menus.part.html`).
- The menu has one width (264px) and no head; the tooltip of a digit has the
  whole shortcut. It floats over the page: under the `+` when it fits, and
  else moved the least that keeps it 8px inside the page (`wb-float.ts`).
- The shortcuts of the menu (Alt+Shift+R, Alt+Shift+0 to 9) work from every
  view. When the sidebar shows another view or is closed, they open the
  Projects view and the menu at the `+`.

## A row

```text
 [codex]  ralphy #3        🤖1 ▣2   19m  ⠹
 [claude] strategy #4   feat-x      2m  ◉
 [cursor] docs #5                   1h  ·
```

- **Mark.** The vendor logo as a one-color SVG in the row's text color,
  from Simple Icons (CC0), Lobe Icons (MIT, Codex and Grok Build) or the vendor's own brand
  page (Antigravity),
  recorded as vendored material, or a letter monogram in a rounded square
  when no logo exists. A plain console
  shows `bi-terminal`. The mark comes with the roster the daemon serves
  (`GET /api/agents`), so the ADE keeps no vendor list.
- **Name.** The console name, without the agent in parentheses: the mark
  shows the agent. The row's tooltip has the whole label, as the window
  title shows it.
- **State**, with no word, last in the row, in a slot as wide as a
  `.head-act` that stays when the row has no state, so every state icon
  sits under the buttons of the heads and every time lines up:
  - `working`: the braille spinner of `ralphy run` (`⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`, 90ms)
    in `--live`, in place of the dot.
  - `waiting`: the gold dot of `.session-state.waiting`, with a halo that
    grows from 0 to 3px over 1.6s, and the name in `--text-strong`.
  - `done`: the grey dot. The row text keeps its color: the agent still
    runs.
  - `done` at a usage limit: `bi-clock-fill` (`.console-row-limit`) at 11px in
    `--danger`, the clock of the plan quota, in place of the dot. The tooltip
    reads "Usage limit reached. Resets 17:07." The grey dot comes back when
    the limit resets. With no known reset, the clock stays until the next turn.
  - `done` after another error: the grey dot, with the tooltip "The last turn
    failed."
  - `silent` and `unknown`: the dots of today.
  - A plain console: nothing, for it has no state to tell.
  - Under `prefers-reduced-motion`, the spinner shows one frame and the
    halo stays still.
- **Background tasks** (`.console-row-tasks`), left of the time, in
  `--live` at `--fs-2xs`: one chip per kind, a Lucide icon of 11px and its
  number. `bot` counts the subagents, `square-terminal` the shells. A kind
  with no task has no chip. They show only while the state is `working`.
  The tooltip names them in words: "Background tasks: 1 subagent, 2 shells".
- **Faint spinner.** While only the background tasks work (the lead's turn
  ended), the row has `.background-only` and the spinner is in
  `--text-muted`. When the lead works again, it is in `--live`.
- **Time** since the state's `since`, left of the state, in `--text-muted`.
  The `since` is when the state began: a new detail, a background count or
  a new turn of a `working` agent does not move it.

## Order

Rows keep the order the consoles were opened in. A state change never
moves a row. A click on `n waiting` in the head scrolls to the next waiting
row and focuses its console.

## Gestures

- **Click.** Selects the row. When the window is in view on the canvas, its
  border flashes gold once. The canvas does not move.
- **Double click, or Enter on a row.** Slides the canvas to the console
  (`slideTo`, 260ms) and focuses its terminal. From another tab it shows
  the Consoles tab first; a console in its own tab opens that tab
  (`revealWindow`). When a maximized console hides the canvas, the console
  opens in its own tab instead (`hiddenByMaximized`).
- **Tap (touch screen).** Closes the sidebar and slides to the console.
- **Right click, or long press.** Opens the context menu. A right click on
  the title bar of any console opens the same menu.

The context menu holds two ways to show the console and the actions the
console already has:

- Show on canvas (off while a maximized console hides the canvas)
- Open in tab
- Rename…
- New conversation… (with its confirmation of today; "New session…" on a
  plain console). A stopped console that has no conversation to leave does not
  list it, and hides the same button of its title bar: Start does it
- Sleep on an agent console that runs, or Start on a console that does not
  run, with the Always on switch of an agent: the
  [Console sleep row](./console-sleep-row.md)
- Close… (with its confirmation of today)

## Owners of the facts

- The list of consoles and their `agent_state`: the daemon's session rows,
  already read by `wb-project.ts`.
- The mark of an adapter: the daemon roster, beside the digit in
  `roster.rs::accelerator`; a new vendor does not compile without a mark.
- The slide: `wb-stage-view.ts`.
