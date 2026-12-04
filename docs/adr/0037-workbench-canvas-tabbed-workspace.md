# ADE canvas: a tabbed workspace with a fixed Consoles tab

Status: accepted (promotes a decision hardened in the shell during PRD #185 and
flagged as a candidate ADR by the ADE build guide; extracted from
`crates/ralphy-daemon/assets/ui/`).
Amended by #305: the fixed tab is renamed Agents → Consoles (display name and
identifier `consoles`); the decision itself is unchanged.
Amended by #342: **Arrange** is retired from the strip's console controls in §2
— tiling now lives in each fence's own chrome, per ADR-0051 §7.
Amended by #358: §3 is widened — a closable tab may also be a **daemon view**,
not only an open file.
Amended 2026-09-22: §3c adds the **slot** — one secondary pane beside the
active tab, holding a pinned tab or a mirror of the active code tab.
Amended by #748: §3d adds the **console tab** — consoles of the stage in
a closable tab with its own pane, on this device only. A tab may hold
columns and rows (amended 2026-10-20). The stage keeps a **shadow** in the
place of a console in a tab (amended 2026-10-24). A pane with a preview
mirrors its editor (amended 2026-11-28).
Amended 2026-12-03 (#1142): §3e moves the button that opens a console from
the strip to the Consoles view of the sidebar.

The daemon ADE (ADR-0032, promoted to the daemon's `/` in #200) lays out
as four columns: **icon rail · sidebar · canvas · Runs panel**. This ADR records
what the **canvas** — the central pane — *is*, so future panes attach to the
established structure instead of reinventing it. It is a reference document, not
a new decision; the shape below is the one already shipped. Vocabulary
(**canvas**, **Consoles tab**, **tab strip**, **ADE session**, **free
console**) lives in [CONTEXT.md](../../CONTEXT.md); the visual language lives in
[ADR-0035](0035-daemon-ui-visual-language.md).

## Decision

### 1. The canvas is a tabbed workspace, not a single view

A **tab strip** (`.tabbar`) runs across the top of the canvas. The pane below it
belongs to whichever tab is active. Tab state and lifecycle live in
`app.js` (`tabs`, `active`, `activate`, `openTab`, `closeTab`); the panes
themselves are owned by the viewer and console modules.

### 2. Tab 0 is the fixed Consoles tab

The first tab is the **Consoles** tab. It is **fixed**: it never closes and cannot
be reordered away from position 0. It hosts the floating agent consoles (the
**ADE sessions** and **free consoles**) over the dotted stage. The console
controls (**New console ▾**, **Arrange**) are pinned to the strip's right edge,
above the workspace, so a floating console can never cover them.

### 3. Files ride in as closable tabs after it

Every opened file becomes a **closable** tab inserted after the Consoles tab. On
open, the pane is chosen by extension (`classify`): markdown renders, binaries
are refused (`open-refused`), everything else opens as source. Closing a file
tab never touches the Consoles tab or its consoles.

### 3b. A closable tab may also be a daemon view (amendment, #358)

The original §3 read as an equivalence: a closable tab **is** an open file, and
the Consoles tab was the single exception. The **Spend** tab (PRD #355) is the
first thing that is neither — it is a **daemon view**: a pane whose content is a
document the daemon serves (`/api/spend`), scoped to the open project, with no
file behind it and nothing on disk to save.

So the invariant is widened, deliberately and once, rather than broken quietly by
each new pane:

- A closable tab is either an **open file** (§3) or a **daemon view**.
- A daemon view's tab id is a **stable literal** (`spend`), not a
  `file:<project>:<path>` key. One tab per view, and re-opening it from the icon
  rail activates the existing one instead of stacking duplicates.
- A daemon view is **never** in the per-client view store (`wb.view.v1`, ADR-0051
  §8). That store restores *open files*; a view's content is derived from live
  daemon state, so restoring it would resurrect a reading of state that has since
  moved — the same reason a `diff:` tab is already excluded.
- Its subject may change while it sits in the background (the Spend tab's subject
  is the open project), so a daemon view **re-reads on activation**. A file tab
  holds bytes; a view holds a question.
- It stays subject to §2: it is inserted after the fixed Consoles tab and can
  never take position 0.

What did **not** change: the Consoles tab is still fixed and still the only
non-closable tab, and an overlay (the Kanban board) is still an overlay. The
choice between "tab" and "overlay" remains the one in Consequences below — this
amendment only says that having chosen *tab*, the content need not be a file.

### 3c. One secondary pane: the slot (amendment, 2026-09-22)

§1 said the canvas shows **one** tab. It now shows one tab **or one tab and a
slot beside it** — and never more. The slot is a *pane arrangement*, not a tab:
it has no entry in the strip, and nothing in §§2–3b changes for it.

- The slot holds **one** of two things. A **pin** — `{ kind: "pin", id }` —
  shows that tab's existing pane to the right of whichever tab is active; any
  closable tab can be pinned. A **mirror** — `{ kind: "mirror" }` — shows the
  active **code** tab a second time, in a second Monaco editor over the **same
  model**: one text, one undo stack, one dirty mark, two scrolls and two
  cursors. A mirror never creates a model; it is an editor, disposed before the
  model it sits over on every path. Image and diff panes do not mirror — the
  mirror waits in state for the next tab that has an editor.
- **A pane with a preview mirrors its editor** *(amended 2026-11-28)*. A
  Markdown, Mermaid, DBML or HTML pane has an editor once it was opened for
  edit, and the mirror shows that editor, never the preview. Before the first
  edit the pane has no editor: its Mirror button is hidden and a mirror waits
  in state. When the pane goes back to its preview, the mirror stays, so the
  preview and its text can be read side by side.
- Activating the pinned tab from the strip **does not unpin** it: the right
  pane takes focus and the left keeps the tab last read there. A click on the
  tab is "look at it", the menu's *Unpin* is "stop showing it beside".
- Closing the pinned tab clears the slot. Detaching it (the pane's own Detach button) goes
  through the same close. The detached popup has one pane and no slot.
- The arrangement is **per-client view** (ADR-0051 §8): the slot and the
  divider's ratio live in `wb.view.v1` beside the open tabs, so a reload shows
  what this browser showed. A pin of a tab the store does not carry (a diff)
  restores as no slot.
- Below **900 px** of canvas the split is unavailable — the canvas paints
  single, the menu greys the two entries, and the slot waits for a wider
  canvas. Nothing stacks vertically: the narrow shape (`@container viewer`)
  already answers a phone.

The decision fold (`WBSplit.resolve`) is a pure function of the active tab, the
slot, the tabs and the canvas width; the shell runs it wherever it tells the
viewer what to paint, and the viewer paints the answer. No daemon verb is
involved (ADR-0036 untouched).

*Rejected:* an editor-group tree (VS Code's model). Two panes cover "same file,
two places" and "two files side by side" — the two cases actually asked for —
and a tree would make every tab operation (close, activate, restore, detach)
answer "in which group". The one-slot shape keeps those answers unchanged.

### 3d. A console may open in its own tab (amendment, #748)

A **+** at the end of the strip lists the consoles on the stage. These are the
rows of the column list (ADR-0051 §5). A pick opens a closable tab of kind
`console`, after the fixed Consoles tab. The tab has its own pane, and the
console fills it.

- **The tab belongs to this device.** Its id is `console:<desk id>` of the
  console it opened for, with a number added when that id is taken. The view
  store keeps it as `consoleTabs: [{id, deskId, title, grid}]`, beside the
  file tabs (ADR-0051 §8). Another device sees no tab. A tab stored before
  the grid (`{deskId, title}`) is read as a grid of that one console.
- **The window moves; it is not copied.** The console's window leaves the
  stage of this page and goes into the pane of the tab. The terminal, its
  socket and the writer slot stay the same, so typing and the PTY size do not
  change hands. The window's box in the pane is the console's size.
- **The stage of this page shows its shadow** *(amended 2026-10-24)*. The
  desk keeps its record: its rect, its lock and its maximize. The tab writes
  nothing to the desk, and another device sees no change. In the console's
  place the stage shows a **shadow**, as for a card on top (ADR-0064): a
  dashed outline with the tab's icon and the console name, at the desk rect.
  Without it a fence looks empty, and something else could be put in that
  place. The shadow is a member of its fence by the title-bar rule: the
  fence counts it, the column list and the + list it under that fence, and
  a fence drag moves it and writes the console's new rect. It is not moved
  by hand. A click on it shows the console's tab. Arrange, the fence's
  columns and a detach leave the console in its tab; a detached fence keeps
  the shadow. The column list, the + and Switch name the console as in a
  tab, and a pick shows that tab. A console that is a column
  leaves the grid when its tab opens, as a console of a detached fence does;
  the grid's own rule (ADR-0051 §5) then decides which console it maximizes.
- **A tab holds a grid of consoles** *(amended 2026-10-20)*. The tab's
  consoles are columns and rows, with the rules of ADR-0051 §5: Slice opens a
  console Right or Down of the one that asked, Swap changes places, the sizes
  are equal, Alt+Shift+arrows move the focus, and at a phone width only the
  first console is painted and Slice becomes Switch. Three things differ from
  the stage. The grid never writes the desk: no console of a tab is the
  maximized console. Restore takes the console out of the tab and back to the
  stage; with one console left the tab has no Restore, because its × does
  the same. A console of another tab is a row of the list that cannot be
  opened or swapped: a console is in one place at a time. The grid is kept
  with the tab, per device.
- **A console in a tab is not moved by hand.** No maximize, move or resize:
  these are for the stage. Lock and close are hidden, as in a column.
- **One console in the tab names it** *(amended 2026-11-03)*. At first it is
  the console the tab opened for. When that console leaves the tab (Restore,
  Swap, or it leaves the page), the first console of the grid in reading
  order names the tab. A rename of the console that names the tab renames
  the tab; no other console changes the name. The tab's id does not change.
  Before this amendment the tab kept the name of a console that had left it.
- **The × only closes the tab.** Every window of the tab goes back to the
  stage, at its rect, maximized when the desk records it as maximized. The
  consoles keep running. A console that leaves the stage leaves its tab's
  grid, and a tab with no console left closes; a console that relaunches
  keeps its place.

### 3e. A console opens from the sidebar (amendment, #1142)

§2 pinned the button that opens a console (today **Consoles ▾**) to the
strip. It moves to the sidebar: the **Consoles view**, above Files in the
Projects view, lists the consoles of the open project, and the `+` in its
head opens the same Consoles menu. The strip keeps Fence and Note. The menu
shortcuts work from every sidebar view: when the sidebar shows another view
or is closed, a shortcut opens the Projects view and the menu at the `+`.
The hidden "Go to" window menu of the strip is removed; the Consoles view
lists the consoles instead. The design is
[docs/design-system/consoles-view.md](../design-system/consoles-view.md).

- **Why the sidebar.** The list of consoles and the action that adds one
  sit together, next to the project they belong to. One place opens a
  console, not two.
- **Cost.** On a phone the sidebar covers the canvas, so opening a console
  takes one more tap (open the sidebar). The shortcuts do not change.

## Rejected alternatives

- **(#748) A console tab that shows the stage with its console maximized.**
  Tried first, and rejected after use: the tab had no pane of its own, so the
  same window had four owners (the desk maximize, the tab maximize, a z-index
  tier and the column grid). A Slice in the tab changed the stage of the
  Consoles tab, and each stage feature needed a new guard.
- **(#748, 2026-10-20) A button that moves the stage's columns into a new
  tab.** Not in the first version: a tab grid is built with Slice inside the
  tab. It can come later, on measured use.

- **A single-view canvas that swaps content (agents *or* a file, never both).**
  Rejected: a human running an agent console needs to open a file without
  tearing down the console. The fixed Consoles tab keeps the live sessions present
  while files come and go beside them.
- **Making the Consoles tab an ordinary, closable tab.** Rejected: the consoles
  are the ADE's reason to exist; a stray close (or reorder) that hides
  them is a footgun with no upside. Fixing tab 0 removes the failure mode.
- **(#358) Making the Spend view an overlay, like the Kanban board.** Rejected:
  an overlay is for something you consult and dismiss, over work you are not
  leaving. Cost is read *against* the work — beside the file the money bought —
  and an overlay cannot be left open beside anything. The board earns its overlay
  by being a full-bleed surface with its own drawer; a project total is not.
- **(#358) A second fixed, non-closable tab.** Rejected: §2's fixedness is
  earned by the consoles being the ADE's reason to exist, where a stray
  close is a footgun with no upside. Closing the Spend tab costs one click to
  reopen and loses nothing — making it permanent would spend a scarce strip slot
  on a view the operator only sometimes wants.
- **A separate window/panel for file viewing** (outside the canvas). Rejected:
  it fragments focus and duplicates the tab machinery; one strip owning both
  agents and files is simpler and keeps the floating-console reflow math
  (`clampAll` on `#workspace`) in one place. (The rejection stands; its reason
  is superseded by [ADR-0051](0051-consoles-stage-plane-and-fences.md) §4 —
  `clampAll` is deleted, and the geometry that replaced it is the stage extent,
  still in one place.)

## Consequences

- New canvas content is a **tab**, not a new region — it joins the strip after
  the Consoles tab and obeys `openTab`/`closeTab`.
- A pane that is not a file now has a **contract to inherit** (§3b) instead of a
  precedent to copy: the next daemon view takes a literal id, stays out of the
  view store, and re-reads on activation, without relitigating any of it.
- The Consoles tab's fixedness is load-bearing: code that reorders or closes tabs
  must special-case index 0. This invariant is the decision, not an accident of
  the current `app.js`.
- Overlays that are explicitly *not* tabs (e.g. the Kanban board, which opens as
  an overlay over the canvas) stay overlays; they are a deliberate exception to
  "new canvas content is a tab," recorded here so the distinction is intentional.
