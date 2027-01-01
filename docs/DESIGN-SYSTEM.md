# ADE design system

This file lists the tokens and the components of the ADE page
(`crates/ralphy-daemon/assets/ui/`). It documents what the code does today.
The source of the values is `styles/01-base.css`. The source of their meaning
is [ADR-0035](./adr/0035-daemon-ui-visual-language.md). The written voice is
[ADR-0065](./adr/0065-the-workbench-written-voice.md). How a page is built
from parts is [ADR-0080](./adr/0080-the-workbench-pages-are-built-from-parts.md).

## The rule

No new component, color, spacing value or keyboard shortcut goes into the
ADE without an entry here. Add the entry in the same change as the
code. A new color or accent is also an amendment to ADR-0035.

The gate checks part of it: stylelint refuses a hex color in any
stylesheet but `01-base.css` (`color-no-hex`). Two values carry an
exception comment with their reason: the white ground of the TOTP QR code
and the Rust file icon.

## Tokens

Every token is a CSS custom property on `:root` in `styles/01-base.css`.
Use the token, never its hex value. Monaco cannot read CSS variables, so
`wb-monaco.ts` repeats some hex values; change both together.
The two veil tokens, `--veil-bg` and `--veil-bg-ended`, are the exception:
they sit beside the veil in `styles/06-consoles.css`
([Console veil](./design-system/console-veil.md)).

### Neutrals

| Token            | Value     | Use                                                  |
| ---------------- | --------- | ---------------------------------------------------- |
| `--bg`           | `#24201c` | Page ground                                          |
| `--chrome`       | `#2b2620` | Rail, sidebar, modal body                            |
| `--surface`      | `#342d27` | Buttons, modal head and foot, menus                  |
| `--surface-hi`   | `#423a31` | Hover: one step up from `--surface`                  |
| `--log-bg`       | `#2a2521` | Command log, text fields, segmented track            |
| `--window-bg`    | `#0c0a08` | Console window ground, behind the terminal           |
| `--border`       | `#4c4239` | Default hairline                                     |
| `--border-focus` | `#7a6d5f` | Focused window and focused field border              |
| `--border-field` | `#867565` | Edge of a text field: 3:1 on the field and the modal |
| `--text`         | `#d4ccc0` | Body text                                            |
| `--text-strong`  | `#e9e1d4` | Headings and `strong`                                |
| `--text-muted`   | `#a49c91` | Paths, status, labels, help text                     |

### Accents

| Token              | Value     | Use                                                        |
| ------------------ | --------- | ---------------------------------------------------------- |
| `--console-text`   | `#e8d9a8` | Gold: the free console, the primary action, the focus ring |
| `--console-bg`     | `#2b2410` | Gold ground                                                |
| `--console-border` | `#5a4a1e` | Gold border                                                |
| `--ink-on-gold`    | `#1a1613` | Dark ink on a gold fill (the current search hit)           |
| `--danger`         | `#ce8174` | Offline, errors, destructive actions                       |
| `--live`           | `#7fae7f` | A live daemon or console, a passed check                   |
| `--info`           | `#6f9fc0` | Planning and sleep states in the Runs trail                |
| `--warn`           | `#d29922` | Amber: needs attention (attention counter, urgent release) |

### Note tones

Six tones for note cards, and two inks for a solid card: `--note-ochre`,
`--note-sage`, `--note-rose`, `--note-slate`, `--note-plum`, `--note-sand`,
`--note-ink-light`, `--note-ink-dark`. Use them only on a note card.

### Type

| Token               | Value                             | Use                                     |
| ------------------- | --------------------------------- | --------------------------------------- |
| `--font-mono`       | `ui-monospace, SFMono-Regular, …` | All chrome                              |
| `--font-ui`         | `ui-sans-serif, system-ui, …`     | Rendered prose only                     |
| `--reading-size`    | `14px`                            | Prose body size                         |
| `--reading-measure` | `100ch`                           | Prose line length                       |
| `--reading-leading` | `1.7`                             | Prose line height                       |
| `--fs-2xs`          | `0.66rem`                         | Badge, kbd hint (10.56px)               |
| `--fs-xs`           | `0.72rem`                         | Chip, small segmented control (11.52px) |
| `--fs-sm`           | `0.78rem`                         | Empty, error and help text (12.48px)    |

The body is 13px, but `rem` is relative to the root, which is 16px. The
chrome uses six steps; every `font-size` in `rem` within 1px of a step
uses its token (decision D5; a value exactly between two steps went up).

| Token      | Value     | Pixels  | Used for                                   |
| ---------- | --------- | ------- | ------------------------------------------ |
| `--fs-2xs` | `0.66rem` | 10.56px | Badge, kbd hint, menu group label          |
| `--fs-xs`  | `0.72rem` | 11.52px | Chip, menu head, foot note, small segments |
| `--fs-sm`  | `0.78rem` | 12.48px | Empty, error and help text, segments       |
| `--fs-md`  | `0.8rem`  | 12.8px  | Button, tab, menu row, text field          |
| `--fs-lg`  | `0.9rem`  | 14.4px  | Settings label, card title, toast          |
| `--fs-xl`  | `1.15rem` | 18.4px  | Large titles                               |

The body (13px) and the modal title inherit their size. A few sizes stay
outside the scale on purpose: `1rem` and larger display sizes, `1.05rem`
(1.6px from a step, more than D5 allows), and sizes in `em` inside
rendered prose, which follow the reading tokens.

## Spacing

The spacing scale is the set of values the chrome already used most.

| Token       | Value    | Pixels |
| ----------- | -------- | ------ |
| `--space-1` | `0.1rem` | 1.6px  |
| `--space-2` | `0.2rem` | 3.2px  |
| `--space-3` | `0.3rem` | 4.8px  |
| `--space-4` | `0.4rem` | 6.4px  |
| `--space-5` | `0.5rem` | 8px    |
| `--space-6` | `0.6rem` | 9.6px  |
| `--space-7` | `0.8rem` | 12.8px |
| `--space-8` | `1rem`   | 16px   |
| `--space-9` | `1.5rem` | 24px   |

New spacing uses a token. 434 declarations use the scale; 276 still hold a
value between two steps (most often 0.35, 0.55, 0.25, 0.45 and 0.7rem).
Such a value moves to the nearest step when its panel changes for other
work. The measures below are the same either way.

Measured in Chromium:

| Place                 | Padding (top, sides)      | Gap    | Height |
| --------------------- | ------------------------- | ------ | ------ |
| Button in a modal     | 4.8px, 11.2px             | 5.6px  | 27px   |
| Button in a toolbar   | 0, 8.8px                  | 5.6px  | 24px   |
| Text field (settings) | 5.6px, 8px                | -      | 28px   |
| Text field (host)     | 5.6px, 8px                | -      | 28px   |
| Menu row              | 5.6px, 8.8px              | 8px    | 27px   |
| Context menu row      | 5.6px, 8.8px              | 8px    | 28px   |
| Menu, context menu    | 4px                       | -      | -      |
| Modal head            | 11.2px, 14.4px            | 8px    | 47px   |
| Modal foot            | 9.6px, 14.4px             | 12.8px | 47px   |
| Settings row          | 11.2px, 0                 | -      | -      |
| Card                  | 12.8px, 14.4px            | -      | -      |
| State badge           | 0.8px, 7.2px              | -      | 17px   |
| Toast                 | 7.2px, 9.6px              | 9.6px  | 42px   |
| Tab                   | 0, 8px right, 11.2px left | 6.4px  | 39px   |

The rhythm: a control is 24 to 28px high. Inside a row, the gap between an
icon and its text is 5.6 to 8px. A container (menu, modal part, card) pads
4px, about 10px or about 14px. The [audit](./design-system/audit.md)
proposes one scale for these values.

## Layers

The components are sorted by layer, as in atomic design. The layer says
what a component may be made of: a component uses only the layers below it.

| Layer                  | Members                                                                                          |
| ---------------------- | ------------------------------------------------------------------------------------------------ |
| Tokens                 | The custom properties above                                                                      |
| Elements (atoms)       | Button, text field, checkbox and switch, icon, kbd hint, chip and badge, status text             |
| Components (molecules) | Segmented control, tab, card, toast, command block, touch key strip, dropdown menu, context menu |
| Components (organisms) | Modal                                                                                            |
| Patterns               | Settings row, modal form, session window, the Runs, Spend and Board panels, note card            |

## Modes

Each component was measured in Chromium in four modes on 2026-11-14:
desktop (1440 × 900), 150% zoom (960 × 600), tablet with touch
(1024 × 768) and phone (390 × 844, touch). Sizes and spacing are the same
in every mode; only text wrapping changes. The phone moves the sidebar over
the canvas (`max-width: 560px`) and shows the [touch key
strip](./design-system/touch-keys.md) on a console. The detached console
and fence pages were not measured.

### Shape and layout

| Token           | Value     | Use                                            |
| --------------- | --------- | ---------------------------------------------- |
| `--radius`      | `4px`     | Buttons, fields, menu rows                     |
| `--rail-w`      | `48px`    | Rail width                                     |
| `--side-w`      | `300px`   | Sidebar width                                  |
| `--side-gutter` | `0.55rem` | One left edge for the whole sidebar column     |
| `--row-h`       | `33px`    | Project row and console title bar height       |
| `--runs-w`      | `400px`   | Runs panel width                               |
| `--kb-inset`    | `0px`     | Height of the on-screen keyboard (set by code) |

### Radius

| Token           | Value   | Use                                  |
| --------------- | ------- | ------------------------------------ |
| `--radius-sm`   | `3px`   | Checkbox, inline code, small buttons |
| `--radius`      | `4px`   | Buttons, fields, menu rows           |
| `--radius-md`   | `6px`   | Menus, session windows, toast        |
| `--radius-lg`   | `8px`   | Cards                                |
| `--radius-xl`   | `10px`  | Modals                               |
| `--radius-pill` | `999px` | Chips, badges, segmented control     |

A circle uses `50%`. A few radii are still literal (1px, 2px, 5px, 7px,
12px); the [audit](./design-system/audit.md) maps them to the scale.

### Depth

| Token            | Value                          | Use                     |
| ---------------- | ------------------------------ | ----------------------- |
| `--shadow-float` | `0 10px 30px rgba(0,0,0,0.55)` | Menus, floating windows |
| `--shadow-modal` | `0 24px 70px rgba(0,0,0,0.6)`  | Modals                  |
| `--shadow-toast` | `0 4px 18px rgba(0,0,0,0.4)`   | Toast                   |

A flat element has no shadow.

### Stacking order

The stacking order, low to high. The consoles use 0 to 120 (`Z_CEIL` in
`wb-console.ts`). A new layer above them gets a token here.

| Token           | Value  | Use                                           |
| --------------- | ------ | --------------------------------------------- |
| `--z-frame`     | `130`  | Frame chrome over the consoles                |
| `--z-panel`     | `150`  | Runs panel; the sidebar on a phone            |
| `--z-rail-menu` | `160`  | The rail while one of its menus is open       |
| `--z-ctxmenu`   | `200`  | Context menu                                  |
| `--z-modal`     | `500`  | Modal scrim                                   |
| `--z-zoom`      | `510`  | Image zoom overlay                            |
| `--z-modal-ask` | `520`  | Confirm and prompt, above the modal that asks |
| `--z-login`     | `900`  | Login gate                                    |
| `--z-dropdown`  | `1000` | Dropdown menu, build notice                   |
| `--z-toast`     | `3000` | Toast                                         |

### Focus

`--focus-ring` is `--console-text`. A control that removes the browser
outline shows focus with `outline: 1px solid var(--focus-ring)` and
`outline-offset: 2px`.

## Components

Markdown front matter uses the existing `.md-body table` style above the body.
Its cells show literal source text, with whitespace and line breaks preserved;
indented lines continue the preceding value. Other lines stay visible as source
text. This display does not interpret YAML values or add an outline heading.

The console tab + menu keeps its button's left edge when it fits. After it
renders, its measured width places it inside an 8px viewport margin. Its
width is bounded by that margin on narrow screens, with scrolling for content.

The [Consoles sidebar view](./design-system/consoles-view.md) lists the
consoles of the open project. Its marks, states and gestures are not built yet.

| Component                                                          | Class                                | Used in  |
| ------------------------------------------------------------------ | ------------------------------------ | -------- |
| [Button](./design-system/button.md)                                | `.btn`                               | 23 parts |
| [Modal](./design-system/modal.md)                                  | `.modal`                             | 15 parts |
| [Date and time](./design-system/date-time.md)                      | none (`wb-time.ts`)                  | All      |
| [Numbers](./design-system/numbers.md)                              | none (`wb-number.ts`)                | All      |
| [Dropdown menu](./design-system/dropdown.md)                       | `.dropdown`                          | 8 parts  |
| [Text field](./design-system/text-field.md)                        | `.set-input`, `.host-input`          | 6 parts  |
| [Segmented control](./design-system/segmented-control.md)          | `.seg`                               | 4 parts  |
| [Container rows](./design-system/container-row.md)                 | `.container-row`                     | 1 part   |
| [Detail pane](./design-system/detail-pane.md)                      | `.containers-detail`                 | 1 part   |
| [More detail](./design-system/more-detail.md)                      | `.more-line`                         | 2 parts  |
| [Consoles view](./design-system/consoles-view.md)                  | `.consoles-pane`, row menu           | 1 part   |
| [Icon](./design-system/icon.md)                                    | `.bi`, `x-icon`                      | 23 parts |
| [Status text](./design-system/status-text.md)                      | `*-empty`, `*-error`, `*-help`       | 18 parts |
| [Chip and badge](./design-system/chip-badge.md)                    | 10 classes                           | 10 parts |
| [Tab](./design-system/tab.md)                                      | `.tab`                               | 1 page   |
| [Context menu](./design-system/context-menu.md)                    | `.ctxmenu`, `.ctx-item`              | 1 page   |
| [Console sleep row](./design-system/console-sleep-row.md)          | `.ctx-row`, `.ctx-switch`            | 1 page   |
| [Console veil](./design-system/console-veil.md)                    | `.console-veil`                      | 1 part   |
| [Switch branch dialog](./design-system/branch-dialog.md)           | `.branch-modal`                      | 1 part   |
| [Checkbox and switch](./design-system/checkbox-switch.md)          | `input`, `.switch`                   | 1 part   |
| [Card](./design-system/card.md)                                    | `.sec-card`                          | 1 part   |
| [Kbd hint](./design-system/kbd.md)                                 | `.kbd`                               | 1 part   |
| [Toast and flash line](./design-system/toast.md)                   | `.wb-toast`                          | Code     |
| [Command block](./design-system/command-block.md)                  | `.rel-cmd`                           | 2 parts  |
| [Touch key strip](./design-system/touch-keys.md)                   | `.session-keys`, `.session-key`      | Code     |
| [Command palette](./design-system/command-palette.md)              | `.palette-modal`                     | 1 part   |
| [Help screen](./design-system/help-screen.md)                      | `.help-modal`                        | 1 part   |
| Zoom bar (`wb-zoom-bar.ts`)                                        | `.zoom-bar`, `.zoom-bar-btn`         | Code     |
| Editor status bar (`wb-editor-status.ts`)                          | `.editor-status`                     | Code     |
| Sheet grid (`wb-viewer-sheet.ts`)                                  | `.sheet-body .tabulator`             | Code     |
| Archive list (`wb-viewer-archive.ts`)                              | `.archive-row`, `.archive-head`      | Code     |
| Neighbor list (`wb-login-neighbors.ts`)                            | `.dropdown`, `.neighbor-item`        | 1 part   |
| Notice bar                                                         | `.build-notice`, `.btn`              | 3 uses   |
| [Plan quota ring](./design-system/quota-ring.md)                   | `.quota-ring`, `.quota-details`      | None     |
| [Machine meter and load summary](./design-system/machine-meter.md) | `.machine-meter`, `.machine-summary` | 2 parts  |
| [Sparkline](#sparkline) and [Time chart](#time-chart)              | none (`wb-chart.ts`)                 | Code     |
| [Resources tab](#resources-tab)                                    | `.resources-tab`, `.resources-item`  | 1 part   |
| [Large chart](#large-chart) and [Stat row](#stat-row)              | `.resources-main`, `.resources-stat` | 1 part   |
| [Top consumers table](#top-consumers-table)                        | `.resources-top`, `.top-table`       | 1 part   |
| [Ports table](#ports-table)                                        | `.resources-ports`, `.ports-table`   | 1 part   |
| [Setup page](./design-system/setup-page.md)                        | `.setup-page`, `.setup-steps`        | 1 part   |
| Plain-http warning line (`wb-login.part.html`)                     | `.help-text`                         | 1 part   |
| Device code (`wb-cloud-storage.ts`)                                | `.cloud-wait`, `.cloud-code`         | 1 part   |

The notice bar is a fixed strip with one line of text in `--danger` on `--bg`
and, when the notice has an act, one [Button](./design-system/button.md).
Three places use it: the update notice (text only), the login notice and the
neighbor bar. The neighbor bar says that another account on this computer
uses Ralphy while the login is off, and its button opens the login setup. It
hides once the login is on.

The modifier `.is-top` puts the strip at the top edge, with the border and the
rounded corners on its bottom side. It is at most 40rem wide, and 2rem narrower
than the window on a small screen.

The neighbor list is a [Dropdown menu](./design-system/dropdown.md) on the
login page, under the login card. Its button reads "Another account on this
computer". Each row is a link with the avatar and the name of a daemon of
another account on this computer; it opens that daemon's page on its own
port. The button shows only when the daemon lists one, and only before login.

The sheet grid is Tabulator's grid in the ADE colors (`07-viewers.css`):
the header and the row numbers on `--surface`, rows on `--chrome` and
`--log-bg` by turns, `--surface-hi` on hover, lines in `--border`. Its sheet
selector and filter are [Text fields](./design-system/text-field.md), as
are the find and page fields of the PDF viewer, and the separator selector
of a csv grid.

The editor status bar is one line under each code editor. It continues
the editor's dark plane: `--window-bg`, a faint `--border` line above it,
`--font-mono` at `--fs-xs`, items at the right. Values are in
`--console-text`, units in a dimmed `--text-muted`. It shows the cursor or
the selection, the line count with an estimate at the wrap column, a token
estimate with the agent reads it takes, the size, the line ending, and the
wrap menu and column field. The two controls have no box: they look like
text, and show `--surface` under the pointer.

The plain-http warning line is a [Status text](./design-system/status-text.md)
help line (`.help-text`) on the login card, with no color or spacing of its
own. It shows only when the page came over plain http on the network. It
sits under the code field and above the button, and says: "This connection
is not encrypted. Anyone on this network can see your password and your
session. A dev tunnel gives an encrypted connection." The "Keep me signed
in" box is then replaced by one more help line: "Keep me signed in is not
offered on a connection that is not encrypted."

The archive list is a table of two columns: the name, indented 1rem for
each folder level, with a `bi-folder` or `bi-file-earmark` icon, and the
size in `--text-muted` at the right. Its header stays on `--surface` at the
top while the list scrolls. The full path and the exact bytes are the
title of a row.

A row of the Worktrees modal (`.worktrees-row`) has a first line 24px high:
the icon, the badge and the buttons are centered on the name, not on the
row. Its `where` line shows the first three origins and "and N more", then
Show more (`.worktrees-more`): a button with no box, in `--console-text`,
underlined under the pointer. It reads Show less while every origin shows.

The Cloud storage row (`.vault-cloud`) sits in the foot of the vault modal,
left of Close, only when a storage provider is set. It is a switch, the
name "Cloud storage" in `--text`, and the state after a "·" in
`--text-muted` at `--fs-xs`. With the switch on, the Lucide `cloud-upload`
icon (`.head-act`) sends a copy now; it is disabled while a send runs. A
failed send shows its state in `--warn` and a "Try again" button with no
box, in `--console-text`, in place of the icon. A cloud conflict is a
card in the body of the modal, shown only while it lasts.

The side choice (`.vault-choice`) is a card in the vault modal that asks the
operator to keep one of two vault files: the file on disk or the one Ralphy
saved last, or the two branches of a merge. Its title is one line in
`--warn` that starts with "⚠". Below it, two boxes side by side
(`.vault-choice-box`, on `--log-bg` with a `--border-field` border): the
name in `--text-strong`, then the time and the counts ("2 files · 3
secrets") in `--text-muted` at `--fs-sm`, then a small
[Button](./design-system/button.md) "Keep this". A side the identity does not
open shows "Opens only with its own password" instead of the counts. Below
520px the boxes stack.

The vault notice (`.vault-notice`) is one line in a box with a `--warn`
border: the text in `--warn`, starting with "⚠", then one accent Button at the
right. It says "⚠ The vault file was deleted." with Restore, or "⚠ This
vault is saved in git." with Remove from git. Once the action is done the
line says what is left to do, in `--live`, starting with "✓", with no button
(`.vault-notice.done`).

Add a file (`.vault-pick`) is a card in the Files tab of the vault modal.
It has the title, the folders of the path as buttons with no box
(`.vault-pick-crumbs`, "›" between them, the last one in `--text`), the
path field, and the folder list of Add a project (`.add-project-list`):
one row per item, a Lucide `arrow-up`, `folder` or `file` icon, and a mark
in `--text-muted` ("Up one folder", "Added"). The chosen file has a
`--focus-ring` outline. Up, Down and Enter move as in Add a project. An
empty vault shows two lines instead (`.vault-ways`): the file tree way and
a `file-plus` icon button that opens the card.

The vault mark is the class `wb-vault` on a row of the file tree, for a file
the vault of the checkout keeps. It is a dot of 6px after the name, in `--live`,
and it does not dim or move the name. The vault entry list (`.vault-entries`)
is one row for each entry in the vault modal: the path in `--font-mono`, then
the state and the time of the last version in `--text-muted`. A state that
needs the operator (`over-limit`, `missing`) is in `--warn`. A warning about an
entry is a `.vault-warning` note in the same card, with a [Button](./design-system/button.md).
The record of uses (`.vault-use-list`) is one row for each use of the vault by
the command line: the secret and the command in `--font-mono`, then the time
and the origin in `--text-muted`.

The profile chips (`.vault-profile-chip`) sit in the head of a secret, after
its name: one pill per vault profile of the secret, at `--fs-xs` on `--log-bg`
with a `--border-field` border, then a "▾" in `--text-muted`. A secret in no
profile shows one chip "No profile" in `--text-muted` with a dashed border.
A click on the chips opens the profile menu (`.vault-profile-menu`), a
[Dropdown menu](./design-system/dropdown.md) under the chips: the head
"Profiles", one checkbox row per profile (`dev` always first, then each
profile a secret is in), a line, and "+ New profile…" in `--console-text`,
which turns into a name field and an Add button. Each change saves at once.
There is no rename. When two secrets of one profile
give the same variable, the second secret shows one line in `--warn` at
`--fs-xs` under its fields (`.vault-profile-clash`): "⚠ DATABASE_URL is also
in "Database" for dev."

The Command button (`.vault-command`) sits in the tab bar of the vault modal
and shows on the Secrets tab only: Lucide `terminal` and "Run with secrets",
a Button with no fill in `--console-text`. It builds a command and runs
nothing. A click opens a [Dropdown menu](./design-system/dropdown.md) panel
(`.vault-command-panel`): a
[Segmented control](./design-system/segmented-control.md) of the profiles (`dev`
first and chosen), the command as a
[Command block](./design-system/command-block.md) in `--console-text` on
`--console-bg` (`.vault-command-line`), one help line in
`--text-muted` at `--fs-xs` with the variable names, a line, and the row
`>_ Open a console with dev` in `--console-text`, which opens a console that
starts in `ralphy vault shell`, in its own console tab, with the focus. A
second click for the same profile shows that console again. The panel hangs
from the right edge of the button.

The device code is the code an operator types on another site to connect
an account (Settings → Cloud storage). It is a row: the QR code of the site's
page on the white `.totp-qr` ground at the left, then three numbered steps
(`.cloud-steps`), the code in `--font-mono` at `--fs-xl`, and a primary
[Button](./design-system/button.md) "Copy code and open Google". Below 560px
the QR code and its help line hide, since the operator is already on the
phone.

Settings → Cloud storage is a [Card](./design-system/card.md) (`.cloud-card`):
the Google Drive [brand mark](./design-system/icon.md) and title, a
[badge](./design-system/chip-badge.md) for the state, a help line, and the
device code, the [switch](./design-system/checkbox-switch.md) of this daemon
or the Buttons. Under the card, each peer is a `.set-row` (`.cloud-peer`): a
`server` icon and its name, a badge when the switch alone does not show its
state, its switch, and one help line (an error line when a send failed). The
rows show only while this daemon is connected.

The Restore list (`wb-cloud-restore.part.html`) is a [Modal](./design-system/modal.md)
built from listed parts. Each cloud copy is a `.set-row` (`.cloud-copy`): the
folder name, a `.cloud-state` line "From (host), newest (date) UTC", and a
[Button](./design-system/button.md) "Choose". The chosen copy opens a
[Card](./design-system/card.md) with two `<select>` [Text fields](./design-system/text-field.md),
the version (newest first) and the project to install into (the project whose
vault is the same copy first), then the Buttons "Add a project…" and "Install".

### Protection line and closed-secret request

The Daemon section of Settings shows one line about how this daemon keeps its
secrets, and only when nothing protects them: the level Owner-only. It is a
`.set-row` (`.protection-row`) with `shield-exclamation` and the label "Secrets", and one
help line (`.set-help`) in the words "Not protected: a copy opens anywhere". At
the other two levels, "Protected by the system" and "Tied to this computer",
the section shows no line. Doctor shows the level at every level.

A secret that does not open is a request of the attention list, kind
`secret-closed` (kind text "A secret does not open"). Its row has no dot and no action. Its detail is the secret, the reason and the one
action that replaces it.

The text below the name of an attention row (`.attention-sub`) is cut at two lines. A click opens
the place that has the rest; on a row with no action, it shows the whole text (`.whole`). Each row
has a "Clear" cross that is always visible, and "Clear all" (`.attention-head`) is above the rows.

### Sparkline

A small chart with no axis, no legend and no cursor: one line over the
last minutes of one value, filled under the line. It shows the trend of an
item in the Resources tab. Code: `sparkline` in `wb-chart.ts`, drawn by
uPlot in a holder `.resources-spark` of 72 × 32 px on `--log-bg`, with a
`--border` line and `--radius-sm` corners.

- The y scale is 0 to 100 %, with a little room at both ends so that a line
  at 0 shows. The x scale is the time of each reading.
- The line is 1 px. Each item names two tokens: CPU `--console-text` on a
  `--console-bg` fill, memory `--info` on a `--surface` fill.
  `wb-chart.ts` reads the values of the tokens with `getComputedStyle`
  when it makes the chart, because a canvas cannot read a CSS variable.
- A reading that is not known is a gap in the line, never 0.
- While its tab is hidden, the chart draws nothing; it draws the last data
  when the tab shows.
- A library that fails to load leaves the text of the failure in the
  holder, in `--text-muted`.

### Time chart

A large chart of one value over time, with axes. Code: `timeChart` in
`wb-chart.ts`, drawn by uPlot; the Performance sub-tab shows it for the
selected item (`03-performance.png`, `04-performance-24h.png`).

- The x axis shows the time of the readings on one line, in the format of the
  browser ([Date and time](./design-system/date-time.md)), with 90px or more
  between two times, each time once. The y axis shows the value. The
  axis text is `--text-muted` at `--fs-xs` in `--font-mono`; the grid and
  the ticks are `--border`.
- Each series names its line and fill tokens, as the sparkline does.
- No legend; the cursor shows a vertical line in `--border-focus`. A chart
  with two lines of different units has its legend in the head of its card:
  a short line in the color of each series, then its name and unit.
- A second scale, on the right, is for a series of another unit that is
  compared at the same time: `side: "right"` on the series and `units` for
  both sides. Both scales start at 0, only the left one draws the grid, and
  each axis writes its unit. The second series has no color under it.
- It shares the rules of the sparkline: colors read when it is made,
  nothing drawn while hidden, the failure text in its place.

### Stats tile

One number of a container over its last load sample, in the Stats tab of the
[Detail pane](./design-system/detail-pane.md) (`containers/03-containers-stats.png`).
Code: `.containers-tile` in `wb-containers-detail.part.html`, built by
`wb-containers-load.ts`.

- A box with a `--border` line, in a grid `.containers-tiles` that wraps: the
  label in `--text-muted` at `--fs-xs`, the value in `--text-strong` at
  `--fs-xl` with tabular figures, and a note in `--text-muted` at `--fs-xs`.
- CPU: the value, and a [Sparkline](#sparkline) `.containers-tile-spark`
  24px high, from 0 to the highest sample (at least 1 %). Memory: the amount,
  `Limit 1.0 GB`, and a bar of its share of the limit. Network and disk: two
  rates, in and out or read and write, and the totals `since start`.
  Processes: the count of PIDs.
- A value that is not known is `—`, never 0.

### Resources tab

A canvas tab `Resources · <machine>`, one per machine, with the id
`resources:<daemon id>` (`local` for this daemon). "Expand" in the load
summary opens it or brings it to the front. It takes the whole canvas: no
viewer pane is put beside it. Code: the component `wbResources`
(`wb-resources.ts`, `wb-resources.part.html`, `styles/14-resources.css`).
The approved mockup is `resources/03-performance.png`.

- The toolbar `.resources-bar`, on `--chrome` with a `--border` line under
  it: a small [Segmented control](./design-system/segmented-control.md)
  (`.seg.seg-sm`, `role="tablist"`) with Performance, Top consumers and
  Ports; at the right the rhythm of the data in `--text-muted` at
  `--fs-xs` (`Every 1 s` on Performance), and a [Button](./design-system/button.md)
  "Detach". A sub-tab that is not built yet is `.unavailable` and
  disabled. Detach moves the tab to a window with the same view, with no
  "Detach" in it; closing the window brings the tab back. "Expand" of a
  detached tab brings its window to the front.
- The item list `.resources-items`, at the left, 15rem wide, on `--chrome`
  with a `--border` line at its right: one row `.resources-item` per item,
  CPU, memory, each GPU, each network interface, then each disk. A row is a button:
  the [Sparkline](#sparkline), then the name in `--text-strong` and up to
  two lines of numbers in `--text-muted` at `--fs-xs` with tabular
  figures. CPU shows `37 %`; memory shows `38 %` and `6.0 of 16.0 GB`; a
  GPU is `GPU` (`GPU 1`, `GPU 2` for two) and shows `18 %` and the name of
  the card; a disk is `Disk C:`, or `Disk /, /home +2` with four volumes, and its
  own name when no volume of it is known. It shows its own name and its model,
  `Disk 0 · WD Blue`, and `25 % busy · 384.0 of 512.0 GB`, or
  `C: 384.0 of 512.0 GB, E: 502.0 of 512.0 GB` with two volumes, or the size
  of the disk when no volume of it is known; an interface shows
  `↑ 4.0 KB/s · ↓ 8.0 KB/s` (sent, then received) and its address, or
  `Not connected`. The selected row is on
  `--console-bg` with a `--console-text` line at its left; hover shows
  `--surface-hi`.
- An interface with no address is not in the list: a button
  `.resources-more` at the end of the list, `+3 interfaces with no address`,
  in `--console-text` at `--fs-xs`, shows them all. The selected one always
  shows. When no interface has an address, all show and there is no button.
- A value that is not known shows `—`, and the row's title says why, with
  the words of the [load summary](./design-system/machine-meter.md).
- In a tab of 560px or less, such as on a phone, the list takes the full
  width and the large chart does not show. A tap on a row shows the chart of
  that item in place of the list, with a [Button](./design-system/button.md)
  `.resources-back`, "All", above it that shows the list again. The rhythm and
  "Detach" do not show.
- "Expand" in the load summary is a button with no box, in
  `--console-text` at `--fs-xs`, at the right of the summary head.

### Large chart

The right side of the Performance sub-tab: the selected item over time
(`resources/03-performance.png`, `resources/04-performance-24h.png`).
Code: `.resources-main` in `wb-resources.part.html`, built by
`wb-resources-performance.ts`.

- A head: the item's name in `--text-strong` at `--fs-lg`, and at the
  right its model in `--text` (a disk's model, a GPU's card, the
  CPU's name with `4 cores, 8 logical processors`).
- A line under it: what the chart shows, in `--text-muted` at `--fs-xs`
  (`% of the CPU in use`, `Read and write, KB/s`), and at the right the
  range buttons, a small [Segmented control](./design-system/segmented-control.md)
  (`.seg.seg-sm.resources-ranges`): `60 s`, `5 min`, `1 h`, `24 h`. Only
  CPU and memory offer `1 h` and `24 h`, the two values the daemon keeps
  for a day; a disk or an interface offers `60 s` and `5 min`. Choosing
  an item that has not the range shows it at `60 s`.
- The [Time chart](#time-chart) `.resources-chart`, 240px high, in a box
  with a `--border` line. CPU and memory use the scale 0 to 100 %; a disk
  draws read and write, an interface received and sent, in KB/s with a
  scale that fits the data.
- CPU has two more buttons left of the ranges, `Total` and `Each core`
  (`.seg.seg-sm.resources-modes`), when the daemon sends its cores. `Each
  core` shows a grid `.resources-cores` in place of the large chart: per
  logical processor a box on `--log-bg` with its number in `--text-muted`,
  its `7 %` in `--text-strong`, and a [Sparkline](#sparkline) 84px high.
  The grid scrolls after 22rem. It offers `60 s` and `5 min` only.
- `60 s` and `5 min` draw the readings of the page, one each second.
  `1 h` draws the daemon's hour (one point each 5 s), then the readings of
  the page. `24 h` draws two lines for each minute: the mean and the peak.
  A range with no data yet draws no points.

### Stat row

The numbers of the selected item, under the [Large chart](#large-chart):
a row `.resources-stats` of `.resources-stat` cells, wrapped when narrow.
Code: `stats` in `wb-resources-stats.ts`.

- A cell is three lines: the label in `--text-muted` at `--fs-xs`; the
  value in `--text-strong` at `--fs-xl` with tabular figures and its unit
  in `--text-muted` at `--fs-xs`; and a line `.resources-stat-note` in
  `--text-muted` at `--fs-xs` that explains the value. A `--border` line
  is between two cells.
- CPU: CPU in use (`Highest in the last hour: 62 %`), Processes
  (`5,240 threads in total`), Up time (`8d 21h`, `Since 15/12, 15:35`).
  Memory: In use (`Of 19.7 GB. Highest in the last hour: 76 %`), then
  Reserved memory on Windows (`Of 40.5 GB, RAM and page file`) or Swap on
  Linux and macOS. GPU: GPU in use, Video memory (`Of 12.0 GB`, or `Shared`
  for a GPU with less than 1 GB of its own). Disk: Busy, Read, Write, and for
  each volume on it `Used on C:` (`Of 931.4 GB, 250.3 GB free`).
  Interface: Received, Sent.
- A fact the note needs that is not known leaves the note out.
- A value that is not known is `—` with no unit, never `0`; the cell's
  title says why, with the words of the
  [load summary](./design-system/machine-meter.md). A disk with no
  volume that Ralphy knows shows one cell, `Size`.

### Fact list

The facts of the selected network interface that change rarely, under its
[Stat row](#stat-row): a `<dl class="resources-facts">` with one row per fact,
the label in `--text-muted` in a column of 7rem and the value in
`--text-strong`. Code: `interfaceFacts` in `wb-resources-network.ts`.

- In this order: IPv4 address, Subnet mask (`255.255.255.0 (/24)`), Gateway,
  IPv6 address, MAC address, Link speed (`585 Mb/s`, `2.5 Gb/s`).
- A fact that is not known has no row. An interface that is not connected
  shows Status, `Not connected`, and its MAC address.
- A value that is a rate or a size belongs in the stat row, not here.

### Top consumers table

The Top consumers sub-tab: the 10 heaviest processes of the machine
(`resources/05-top-consumers.png`). Code: `.resources-top` in
`wb-resources.part.html`, the component `wbResourcesTop`
(`wb-resources-top.ts`), `styles/14-resources.css`.

- A line `.top-note` in `--text-muted` at `--fs-xs` says what the table
  is: `The 10 heaviest, every 5 s. Sort by a column. "—": the system does not
  let Ralphy read it.` When the system refuses the value of the sort for some
  processes, it adds `Processes left out, because the system does not let
  Ralphy read them: 312.` Before the first reading it says why there are no
  rows, with the words of the [load summary](./design-system/machine-meter.md).
- A table `.top-table` at the full width, on `--log-bg`, with a
  `--border` line under each row. The head row is on `--chrome` in
  `--text-muted` at `--fs-xs`. The figure columns are right aligned with
  tabular figures.
- The columns: Name, CPU, Memory, I/O, Belongs to, User. CPU, Memory and
  I/O are sortable: the head is a button with no box, and the sorted one
  is in `--text-strong` with a `▾` after it. A click on another one sorts
  by it. The table is always sorted from the heaviest.
- Name is the process name in `--text-strong`, then its executable path in
  `--text-muted`; the title is `PID <n>`. A name or a path is text, never
  markup. CPU is `31.4 %`, of the whole machine. Memory is `2.1 GB` or
  `640 MB`. I/O is `12.0 MB/s`, read and write together.
- Belongs to is the console, the engine container or the service that holds
  the process. A console is a button with no box in `--console-text`
  that shows the console: its own tab when it has one, else the Consoles
  tab. In the window of one machine (Detach) it is text. A container or a
  service is text. A process that belongs to none shows `—`, and its title
  says so.
- A value that is not known shows `—` and its title says why, with the
  words of the load summary: never `0`. On the first reading CPU and I/O
  are not known yet.
- In a tab of 560px or less a process takes two lines: the name, CPU, Memory
  and I/O, then what it belongs to. The path, GPU and User do not show.

### Ports table

The Ports sub-tab: the open TCP and UDP ports of the machine
(`resources/06-ports.png`). Code: `.resources-ports` in
`wb-resources.part.html`, the component `wbResourcesPorts`
(`wb-resources-ports.ts`), `styles/14-resources.css`.

- A search field `.ports-search`, a [Text field](./design-system/text-field.md)
  with the placeholder `Port, for example 8080`, a
  [checkbox](./design-system/checkbox-switch.md) in the label `.ports-system`,
  and the line `.ports-note` after them in `--text-muted` at `--fs-xs`:
  `Open ports, every 10 s.` Before the first reading
  the line says why there are no rows, with the words of the
  [load summary](./design-system/machine-meter.md). When the read stopped
  early, it adds the reason. The field keeps the rows whose port number
  holds what is typed, the ports of the system too.
- The checkbox says `Show system ports (14)`, with their count. It is off when
  the tab opens, and it does not show when no row is of the system.
- A table `.ports-table`, in the style of the
  [Top consumers table](#top-consumers-table): the head row on `--chrome`,
  a `--border` line under each row, the port right aligned with tabular
  figures. The columns: Port, Type (`TCP` or `UDP`), Access, Belongs to,
  Process, Connections, CPU, Memory, I/O, and one with no head for the
  action. The rows are in the order of the daemon: by port. In a table
  of 960px or less the CPU, Memory and I/O columns do not show; at 720px
  Connections and the PID do not either, at 560px Type does not, and at 440px
  Belongs to does not. A long name is cut there.
- Access is a tag `.ports-access`: `Local` in `--text-muted`, or `Network` in
  `--warn`. Its title says who can connect, `Only this computer can connect.`
  or `Other computers can connect, if the firewall allows it.`, then the
  addresses.
- Belongs to is as in the Top consumers table: a console is a button, any
  other holder is text, none is `—`. When the process is not known, the title
  of `—` is the reason the PID has.
- Process is the name in `--text-strong`, then the PID in `--text-muted`.
  A name is text, never markup. The title of the name gives the program
  file, the user and how long it runs. A value that is not known shows `—`
  and its title says why: never `0`.
- One action for each row, a [Button](./design-system/button.md) at the end
  of the row. It is "Open", a link to `http://localhost:<port>` in a new
  tab, when the page is at a loopback address, the machine is the daemon
  of the page, and the port can be a page: TCP, not of the system, and not
  22, 1433, 3306, 5432 or 6379. In every other case it is "Copy address", which copies the
  address and the port; after it, the button says "Copied". The link never
  uses the address of another machine.

The count is the number of `*.part.html` files and pages that use the
class, measured on 2026-11-14 with `grep -l`. "Code" means the element is
built in TypeScript, not in a part.

Larger patterns have their own ADR and CSS file and are not listed as
components: the session window (ADR-0035 §4), the note card (ADR-0064),
the Runs, Spend and Board panels.

## Keyboard

Read from the code on 2026-11-14, at commit `55928b55`. The files are in
`crates/ralphy-daemon/assets/ui/`; the line is the line of the listener or
of the binding. A new shortcut gets a row here in the same change as its
code. How each component shows its keys: [Keyboard](./design-system/keyboard.md).

### The keyboard model

Decided on 2026-11-14 in [ADR-0087](./adr/0087-the-workbench-keyboard-is-one-command-list.md).
Built so far: the list (`COMMANDS` in `wb-commands.ts`) and its one
listener. Each page shortcut is a command of the list; a component binds
its action with `bindCommand`, and the Code column below names that line.
A terminal asks the list before it gives a chord to the page. The
[command palette](./design-system/command-palette.md) and the
[help screen](./design-system/help-screen.md) are built.

- **No prefix key.** A page shortcut is one chord: Alt+Shift (⌥⇧ on a Mac)
  and one more key. Only `/`, `?` and Ctrl+Shift+F (Cmd+Shift+F) differ;
  `/` and `?` work only with the focus outside a text field, an editor and
  a terminal.
- **One list of commands.** Each page shortcut is a command in one module:
  id, label, keys, "can it run now", action. One document listener runs it.
  The palette, the help screen and every key hint read the same list.
- **The terminal keeps its keys.** In a terminal every key goes to the
  child program, except a chord whose command can run now.
- **No key only to leave a terminal.** A command that opens or focuses
  something moves the focus. What it opens gives the focus back to the
  terminal when it closes.
- **Command palette:** Alt+Shift+P, also from a terminal. It lists the
  commands that can run now, with their keys; `/` stays the search.
- **Help screen:** `?`, or Alt+Shift+/ from anywhere, or a row of the
  palette. It shows the list, the keys inside components, and the line
  "In a terminal, every other key goes to the program."
- **Keys the list refuses:** a key without Alt+Shift (except the three
  above); a chord with Ctrl or Cmd (Ctrl belongs to the program, Cmd to the
  browser and the system); Escape, Tab, F1 to F12 alone; the keys a browser
  keeps (Ctrl or Cmd with W, T, N or Q; Ctrl+Shift+N, P, T, C, I or J;
  Cmd+Option+I; F11; F12; Alt+F4). Ctrl+Insert stays the copy key of a
  terminal on Windows and Linux; on a Mac it is Cmd+C.
- **Keys inside a component** stay in the component, and a component that
  takes Escape or Enter stops the event.
- **Fixed keys.** A person cannot change them.
- **Shown for the system:** "⌥⇧3" on a Mac, "Alt+Shift+3" elsewhere. On a
  Mac the fence keys need Fn; the palette reaches a fence by its name.

### The rules the shortcuts follow today

- A page shortcut uses **Alt+Shift** with no Ctrl and no Meta. Keys are
  matched on `e.code`, so the keyboard layout does not change them.
- A page shortcut does nothing while `$store.modals.consoleShortcutsBlocked()`
  is true: no login, a blocking dialog or "What's new" is open, or the focus
  is in an input, a textarea, an editable element or the code editor
  (`wb-modals-store.ts:229`). The helper input of a terminal is a textarea,
  so a terminal blocks them too, except where the next rule says otherwise.
- A terminal gives an Alt+Shift chord to the page only when a command of
  the list can run now and does something; it runs the command before xterm
  sees the key (`chordTaker`, `wb-console-press.ts:29`). The commands that
  pass a terminal are the digits, R, F1 to F12 and the arrows. Every other
  key in a terminal goes to xterm, and xterm sends it to the child program.
- The dialogs built in TypeScript (`wb-messages.ts`, `wb-console-worktree.ts`,
  `wb-notes-menus.ts`) listen on the document in the capture phase and stop
  Escape and Enter, so a terminal does not take them first.

### Shortcuts

| Action                                                                                 | Keys                                   | Component                   | Code                                                   |
| -------------------------------------------------------------------------------------- | -------------------------------------- | --------------------------- | ------------------------------------------------------ |
| Open the command palette                                                               | Alt+Shift+P                            | Command palette             | `wb-palette.ts:37`                                     |
| Show the keyboard shortcuts                                                            | `?`, or Alt+Shift+/ from anywhere      | Help screen                 | `wb-help.ts:59`                                        |
| Open the search: files when a project is open, projects otherwise                      | `/`                                    | Page                        | `wb-wire.ts:448`                                       |
| Open the files search, also from the code editor and from a terminal                   | Ctrl+Shift+F (Cmd+Shift+F on macOS)    | Page                        | `wb-wire.ts:459`                                       |
| Run the row with that digit in the Consoles menu                                       | Alt+Shift+0 to 9                       | Consoles view `+`           | `wb-console-menu.ts:168`                               |
| Open the Consoles menu on its command field                                            | Alt+Shift+R                            | Consoles view `+`           | `wb-console-menu.ts:178`                               |
| Go to fence 1 to 12                                                                    | Alt+Shift+F1 to F12                    | Fences menu                 | `wb-consoles-tab-menus.ts:328`                         |
| Walk the columns (Left, Right) and the rows of a column (Up, Down), or else the fences | Alt+Shift+arrows                       | Stage                       | `wb-consoles-tab.ts:449`                               |
| Copy the selection of a terminal                                                       | Ctrl+Insert                            | Terminal                    | `wb-console-press.ts:46`                               |
| End the drag of a window where it is                                                   | Escape                                 | Session window              | `wb-stage-window-gestures.ts:199`                      |
| Scroll the stage sideways                                                              | Shift+wheel                            | Stage                       | `wb-stage-view.ts:428`                                 |
| Close the top modal                                                                    | Escape                                 | Modal                       | `wb-modals-store.ts:177`                               |
| Keep the focus inside the top modal                                                    | Tab, Shift+Tab                         | Modal                       | `wb-modals-store.ts:185`                               |
| Confirm, when no button has the focus                                                  | Enter                                  | Confirm dialog              | `wb-confirm-dialog.part.html:16`                       |
| Send the answer                                                                        | Enter                                  | Prompt dialog               | `wb-prompt-dialog.part.html:32`                        |
| Cancel; confirm when the confirm button has the focus                                  | Escape; Enter                          | Confirm built in TypeScript | `wb-messages.ts:120`                                   |
| Cancel; create the worktree (or cancel, when Cancel has the focus)                     | Escape; Enter                          | New worktree dialog         | `wb-console-worktree.ts:133`                           |
| Close the Markdown help                                                                | Escape, or Enter on Close              | Note help dialog            | `wb-notes-menus.ts:247`                                |
| Switch to the first branch in the list, or create the branch typed                     | Enter                                  | Branch dialog               | `wb-branch-dialog.part.html:30`                        |
| Move in the folder list; take the folder; add the project                              | Up, Down; Enter or Tab; Enter          | Add a project dialog        | `wb-add-project-dialog.ts:85`                          |
| Move in the file list; open the folder or add the file                                 | Up, Down; Enter                        | Vault modal, Add a file     | `wb-vault-dialog.part.html:201`                        |
| Add the new profile                                                                    | Enter                                  | Vault modal, profile menu   | `wb-vault-dialog.part.html:337`                        |
| Go to the next step; check the host again                                              | Enter                                  | Hosts dialog                | `wb-hosts-dialog.part.html:65`, `:155`                 |
| Confirm the update with the code                                                       | Enter                                  | Update dialog               | `wb-release-dialogs.part.html:61`                      |
| Send the password; cancel                                                              | Enter; Escape                          | Security step-up            | `wb-security-dialog.part.html:20`                      |
| Save the password                                                                      | Enter                                  | Security dialog             | `wb-security-dialog.part.html:90`, `:94`               |
| Confirm the authenticator code and turn the login on                                   | Enter                                  | Security dialog             | `wb-security-dialog.part.html:56`                      |
| Save the Telegram token                                                                | Enter                                  | Settings dialog             | `wb-settings-dialog.part.html:185`                     |
| Go back one box and clear it; move between the boxes                                   | Backspace on an empty box; Left, Right | Login code                  | `wb-login.ts:123`                                      |
| Move between the enabled rows, wrapping at the ends; go to the first or last row       | Up, Down; Home, End                    | Dropdown menu, context menu | `wb-arrow-keys.ts:116`                                 |
| Close the open menus; the focus goes back to where it came from                        | Escape                                 | Dropdown menu, context menu | `wb-arrow-keys.ts:129`                                 |
| Move between the tabs; go to the first or last tab                                     | Left, Right; Home, End                 | Tab list                    | `wb-arrow-keys.ts:116`                                 |
| Open the tab that has the focus                                                        | Enter, Space                           | Canvas tab                  | `index.html:276`                                       |
| Close the menu                                                                         | Escape                                 | Checkout menu               | `wb-console-checkout.ts:261`                           |
| Close the menu                                                                         | Escape                                 | Encoding menu               | `wb-viewer-encoding.ts:129`                            |
| Swap in the first console of the list; close the menu                                  | Enter; Escape                          | Columns menu filter         | `wb-consoles-tab-columns.part.html:39`                 |
| Run the command; close the field                                                       | Enter; Escape                          | Consoles menu command field | `wb-consoles-tab-menus.part.html:60`                   |
| Clear the field                                                                        | Escape                                 | Projects search             | `index.html:168`                                       |
| Search now; close the search                                                           | Enter; Escape                          | Files search                | `wb-files.part.html:69`                                |
| Open the diff of the row                                                               | Enter                                  | Changes panel               | `wb-changes-panel.part.html:81`, `:104`                |
| Save the name; cancel                                                                  | Enter; Escape                          | Console title               | `wb-console-title.ts:321`                              |
| Save the name; cancel                                                                  | Enter; Escape                          | Fence name                  | `wb-stage-fences.ts:245`                               |
| Save the title; cancel                                                                 | Enter; Escape                          | Note title                  | `wb-notes-chrome.ts:107`                               |
| Save the file name; cancel                                                             | Enter; Escape                          | Note rename                 | `wb-notes-chrome.ts:336`                               |
| Save the note                                                                          | Ctrl+S (Cmd+S)                         | Note card                   | `wb-notes-build.ts:167`                                |
| Leave the editor; a second Escape leaves the card                                      | Escape                                 | Note card                   | `wb-notes-build.ts:167`                                |
| Apply the diagram; cancel                                                              | Ctrl+Enter (Cmd+Enter); Escape         | Diagram editor in a note    | `crates/ralphy-daemon/vendor-build/crepe/entry.js:666` |
| Save the file                                                                          | Ctrl+S (Cmd+S)                         | Code editor                 | `wb-file-viewer-code.ts:77`                            |
| Next match; the match before; close                                                    | Enter; Shift+Enter; Escape             | Markdown search             | `wb-viewer-markdown.ts:229`                            |
| Next match; the match before; clear the field                                          | Enter; Shift+Enter; Escape             | Container log search        | `wb-containers-detail.part.html`                       |
| Zoom in; zoom out; fit; close; keep the focus inside                                   | `+` or `=`; `-`; `0`; Escape; Tab      | Zoom overlay                | `wb-zoom-overlay.ts:183`                               |
| Zoom in; zoom out; fit, in a pane that zooms an image                                  | `+` or `=`; `-`; `0`                   | Zoom bar                    | `wb-zoom-bar.ts:118`                                   |
| Delete the selected rows                                                               | Delete (Cmd+Backspace on macOS)        | Files tree                  | `wb-files-delete.ts`                                   |
| Rename                                                                                 | F2 (Enter on macOS)                    | Files tree                  | `wb-files-mount.ts:153`                                |
| Show the properties                                                                    | Alt+Enter                              | Files tree                  | `wb-files-mount.ts:178`                                |

Keys that come from a library and are not listed: the arrow keys of the
files tree (Wunderbaum), the keys of the code editor (Monaco) and of the
note editor (Milkdown), and every key that a terminal sends to its child
(xterm). The touch key strip is a row of buttons, not shortcuts:
[Touch key strip](./design-system/touch-keys.md).

### Conflicts

Found by reading the code and the vendored xterm (`vendor/xterm.js`).
Conflicts 1 to 4 were then tried in Chromium on 2026-11-14, on a daemon
with its own port and scratch store; each one happened as written. The
diagram editor keys were tried the same way and work.

1. **Fixed: an Alt+Shift chord that the page took from a terminal could be
   lost.** The terminal gave Alt+Shift+0 to 9 and Alt+Shift+R to the page
   always, also when the page then had nothing to do. Now the terminal asks
   the list, and a chord whose command cannot run goes to the child program.
   Code: `wb-console-press.ts:29`. Issue #953.
2. **Fixed: Alt+Shift+F1 to F12 did not work from a terminal.** The fence
   command now passes a terminal, as the digits, R and the arrows do. Code:
   `wb-commands.ts` (`fence.go`). Issue #954.
3. **Fixed: Escape during a window drag went to the child program.** The
   drag now listens in the capture phase and stops the Escape. Code:
   `wb-stage-window-gestures.ts:199`. Issue #955.
4. **Fixed: the Escape that closed the checkout menu was not stopped.** It is
   stopped now. The encoding menu (`wb-viewer-encoding.ts:129`) keeps the old
   shape; it opens in a file viewer, away from a terminal. Code:
   `wb-console-checkout.ts:261`. Issue #955.
5. **Alt+Shift on Windows.** With two or more keyboard layouts installed,
   Windows can use Left Alt+Shift to change the input language. Every page
   shortcut starts with Alt+Shift. Not measured with the ADE.

Checked, and no conflict found:

- `/` stays in a terminal: the terminal's textarea blocks the shortcut.
- Ctrl+Shift+F in a terminal: xterm sends nothing for Ctrl+Shift with a
  letter and lets the event go on, so the page takes it and the child
  program loses nothing.
- Ctrl+Insert copies only when the terminal has a selection; with no
  selection the key goes to the child program. Ctrl+C always goes to the
  child program. Ctrl+Shift+C is not used: in Chrome and Edge it opens the
  developer tools, and a page cannot take it.
- Ctrl+S is taken only in a note card and in the code editor. In a
  terminal, Ctrl+S goes to the child program.
- Alt+Shift+arrows and Shift+Alt+F of the code editor: the page shortcuts
  are blocked while the code editor has the focus.
- The keys of a modal: the modal keeps the focus inside, so a terminal does
  not have the focus while a modal is open.

### Gaps

- Fixed: every dropdown menu and the context menu close on Escape, and the
  focus goes back to the element it came from. A field inside a menu keeps
  its own Escape. Issue #956.

## Measuring a change

A change to the styles is measured before and after, in a real browser,
against a daemon on its own port and scratch store:

```sh
python tests/browser/workbench/wb_design_measure.py .ralphy/m-before
# change the styles, rebuild, then:
python tests/browser/workbench/wb_design_measure.py .ralphy/m-after
python tests/browser/workbench/wb_design_measure_diff.py \n  .ralphy/m-before/measure.json .ralphy/m-after/measure.json
```

A change that should not move anything gives `diffs: 0`. The focus of the
Files search field can differ between two runs of the same code: it is
timing, not a change.

## Audit and plan

What is not consistent today, the decisions to make, the proposed tokens
and shared classes, and the order of the work:
[audit](./design-system/audit.md). Nothing in it is applied yet.

Two colors are outside the palette on purpose: `#dea584`, the Rust file
icon in the file tree (file type icons keep their brand colors, as the
devicon icons do), and `#fff`, the ground a QR code needs to scan.
