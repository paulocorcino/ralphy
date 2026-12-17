# Setup page and step indicator

Status: partly built (step 1 and the code prompt). Approved on a prototype
on 2026-12-10 (#1222). The steps and their rules are in
[ADR-0102](../adr/0102-the-first-start-names-the-daemon-and-the-ade-finishes-the-setup.md) D7.

The setup page leads a new operator through four steps, from a daemon with
no settings to an agent console open in a project.

Layer: page. Made of: [Card](./card.md) shape, [Button](./button.md),
[Text field](./text-field.md), [Checkbox and switch](./checkbox-switch.md),
[Status text](./status-text.md) and the step indicator (new).

## Place

- A full page before the ADE (`.setup-page`), on `--bg`, like the login
  page. Nothing of the ADE shows behind it.
- One card in the middle (`.setup-card`): at most 40rem wide, `--chrome`,
  a `--border` line, 12px corners, 1.6rem inside. On a phone (520px wide or
  less) the card takes the full width, with 12px around it, and starts at
  the top.

## The card, from top to bottom

1. The head (`.setup-top`): at the left the avatar in a `.login-mark` and
   "Set up Ralphy"; at the right the step indicator. On a phone the
   indicator goes under the brand, at the left.
2. The title of the step (`.setup-title`): `--fs-xl`, `--text-strong`.
3. One or two lines that say what the step is for (`.setup-lead`):
   `--fs-md`, `--text-muted`.
4. The content of the step.
5. The action row (`.setup-actions`), under a `--border` line.

## Step indicator

- `.setup-steps`: the text "Step N of 4 · NAME" in `--fs-sm`,
  `--text-muted`, with the name in `--text` and bold. Under it, four bars
  (`.setup-bar`): 28 × 4 px, round ends, 4px apart.
- Bar colors: a done step `--live` (`.is-done`), the current step
  `--console-text` (`.is-current`), a later step `--border`. The palette
  has no `--accent`; `--console-text` is the accent, as on `.btn.accent`.
- The names: Name, Security, Project, First agent.
- A screen reader reads the text, through `aria-label` "Step N of 4, NAME".
  The bars are decoration.

## Actions

- Back at the left: a plain `.btn` with `bi-arrow-left`. It shows the step
  before, with what that step holds; going back records nothing, and
  Continue records the step again. It is hidden on step 1, after the setup
  ended, and on step 3 on the setup gate (step 2 ends with a login there),
  and keeps its place.
- Skip and the main act at the right: Skip is a plain `.btn`; the main act
  is `.btn.accent` with `bi-arrow-right`, and is the last button.
- The main act reads "Continue" on steps 1 to 3. On step 4 it names the
  agent picked: "Open Claude". It opens the ADE with the project and the
  agent console open. There is no summary screen.
- On a phone the three buttons stay in one row.

## The steps

- **1 Name.** A name field (`.login-input` at `--fs-lg`, normal letter
  spacing, the text shown in lowercase) filled from the host name. Under it
  the rule in `.login-hint`: "Lowercase letters, digits and hyphens. At
  most 32 characters." While the operator types, a name of the wrong shape
  shows its problem in `.login-err` and Continue is disabled. A reserved
  word passes this check; the daemon refuses it on Continue, and its reason
  shows in the same place. Under it the twelve
  avatars in a grid (`.setup-avatars`) of 40px squares on `--surface`; the
  picked one has a `--console-text` line on `--console-bg`.
- **2 Security.** The title "Who can open Ralphy?" and two choices
  (`.setup-choice`, `--surface`, `--border`, `--radius-lg`), each a radio
  with a bold title and one help line. The picked choice has a
  `--console-text` line.
  - "No login": anyone who uses this computer can open Ralphy. It is the
    choice that skips the step, so the step has no Skip button.
  - "Log in with a code from your phone": under it two numbered steps
    (`.setup-login-steps`). 1 "Add Ralphy to an authenticator app": a
    "Show the QR code" `.btn.accent`, then one centered panel (`.setup-qr`,
    `--log-bg`, `--radius-lg`) with the QR code at 216px on its white ground, one
    help line and an 11rem field for the 6 digits, its text centered. The
    6th digit confirms the code at once, except on a shared host, where
    Continue sets the password first. Once it is added, "The app is added."
    in `--live`. 2 "Add a password (you can skip this)": one help line
    that says a password alone does not turn on the login, and two fields
    in one row, "Password" and "Same password again".
  - On a shared host only the second choice shows, and it is picked.
- **3 Project.** With no project, a dashed box (`.setup-empty`,
  `--border-focus`) with `bi-folder-plus` in a 40px square on
  `--console-bg`, "No project yet." and an "Add project…" `.btn.accent`
  that opens the Add project dialog of the project menu. Once a project is
  added, the box becomes its card (`.setup-project`, `--surface`,
  `--radius-lg`): the folder square, the name in `--text-strong`, a pill
  with the system icon and the place ("This computer · Windows 11", or the
  peer's environment), the branch, and under them the path in
  `--font-mono` and `--console-text` on `--bg`, cut with an ellipsis and
  whole in its tooltip. At the right "Added" in `--live` with
  `bi-check-lg`. Under the card, a help line and an "Add another…" `.btn`.
  The card shows the open project, else the first one, of this daemon or a
  peer.
- **4 First agent.** A grid of tiles (`.setup-agents`), four in a row and
  two on a phone, one per roster row, the agents that can start first. A
  tile (`.setup-agent`, `--surface`, `--radius-lg`) shows the agent mark
  the roster serves at 28px, the name in `--text-strong`, and "Ready" in
  `--live`. The picked tile has a `--console-text` line on
  `--console-bg`. A tile not found has a dashed line, no fill, a dimmed
  mark, "Not installed" in `--text-muted` and the roster reason in its
  tooltip; it is picked only by its "Try anyway" link. Once picked, its
  mark is not dimmed and its state reads "Will try" in `--console-text`. A
  help line under the grid says what Try anyway is for; when the picked
  agent was not found, a line says Ralphy will try it and that the console
  may not start. With no agent found, the step says to run `ralphy doctor`.
- Radios and checkboxes use `accent-color: var(--console-text)`.
