# Modal

A dialog over a dimmed page. It has a head, a body and a foot. Classes
`.modal-scrim`, `.modal`, `.modal-head`, `.modal-foot`.

Layer: component (organism). Made of: [buttons](./button.md), [icons](./icon.md), `.modal-x`, [text fields](./text-field.md), [cards](./card.md), [status text](./status-text.md).

## When to use it

- Use it for a task that needs the whole attention of the operator:
  settings, security, adding a host, confirming a delete.
- Use the confirm dialog (`askConfirm()`) for a yes or no question. Do not
  use the browser's `window.confirm`.
- Use the prompt dialog (`askPrompt()`) to ask for one line of text.
- Use a [Dropdown menu](./dropdown.md) for a short list of choices that does
  not need a form.

## Reference markup

From `wb-confirm-dialog.part.html` (bindings shortened):

```html
<div class="modal-scrim" x-cloak
     x-bind="$store.modals.scrim('$store.modals.confirmModal.open',
             () => $store.modals.confirmRespond(false))">
  <div class="modal confirm-modal" role="alertdialog" aria-modal="true"
       :aria-label="$store.modals.confirmModal.title">
    <div class="modal-head">
      <i class="bi bi-question-circle"></i>
      <span class="modal-title" x-text="$store.modals.confirmModal.title"></span>
      <span class="spacer"></span>
      <button class="modal-x" @click="$store.modals.confirmRespond(false)"
              title="Close"><i class="bi bi-x-lg"></i></button>
    </div>
    <p class="confirm-body" x-text="$store.modals.confirmModal.message"></p>
    <div class="modal-foot">
      <button class="btn" …>Cancel</button>
      <button class="btn accent" …>Confirm</button>
    </div>
  </div>
</div>
```

Every scrim takes its behavior from `$store.modals.scrim(openFlag, close)`
in `wb-modals-store.ts`. A click on the scrim closes nothing, so a stray
click does not lose what the modal holds. Only its own buttons and Escape
close it.

## Spacing

Measured in Chromium on 2026-11-14. Head: padding 11.2px 14.4px, gap 8px, 47px high. Foot: padding 9.6px 14.4px, gap 12.8px, 47px high. Body: set by each modal. Radius 10px.

## Modes

Below 560px the Settings modal is one column: the section list on top, at most 35% of the screen high with its own scroll, then the section. A field may drop under its label. Measured at 390px: no field is cut, and the content is 344px wide.

## Parts

| Part           | Look                                                                                                      |
| -------------- | --------------------------------------------------------------------------------------------------------- |
| `.modal-scrim` | Fixed, `z-index: 500`, `rgba(8,6,5,0.62)`, 2px blur                                                       |
| `.modal`       | `--chrome`, `--border`, radius `10px`, width `min(880px, 96vw)`                                           |
| `.modal-head`  | `--surface`, icon in `--console-text`, `.modal-title` weight 600, optional `.modal-sub` in `--text-muted` |
| `.modal-x`     | 24px square, `--text-muted`; hover `--surface-hi`                                                         |
| `.modal-foot`  | `--surface`; optional `.foot-note` in `--text-muted`                                                      |

## Variants

The width is set by a second class: `confirm-modal`, `prompt-modal`,
`security-modal` (`560px`), `run-modal`, `host-modal`, `plan-modal`. The
confirm and prompt scrims use `z-index: 520`, so they show above a modal
that opened them. A danger confirm shows `bi-exclamation-triangle` in
`--danger` in its head and a `.btn.danger` in its foot.

The vault modal (`vault-modal`, `720px`, in `wb-vault-dialog.part.html`)
opens from the vault button of the FILES bar, and from a click on the
`.ralphy.vault` file at the root of the FILES tree. Its head shows Ralphy's own
`vault` icon, the title "Vault", and an "Open" `.sec-badge` while the vault is
open. An open vault shows a [Segmented control](./segmented-control.md) with
the tabs Files, Secrets and History, in a `.vault-tabbar` that ends with the
add icon of the tab shown; each tab is a `.vault-panel`, cards and rows keep
the card spacing (`--space-7` apart, rows padded `--space-4`), and
the type of a secret field is a small segmented control (Text, Hidden). The
actions of a file row, of a secret row and of the file view (add a file, new
secret, back to the version, download, close the view) are icon buttons (`.head-act`, a
16px lucide icon, a `title` and an `aria-label`); the one that deletes turns
`--danger` on hover. Its body has one section per state of
the checkout's vault: no vault (a password field, a confirm field and the
rule "at least 15 characters"), closed (a password field), and open. A hidden
`.vault-account` field names the password for the browser: "Ralphy vault ·
project". The fields that set a password are `new-password`; the fields that
open or check the vault are `current-password`, so the browser fills them. Its
foot has Cancel and one `.btn.accent`: Create or Open. A wrong password or
a refused one is a `.side-error` line in the body; the password is never
shown back. A vault file that git tracks, or that was deleted, shows a
`.vault-notice` in the body (DESIGN-SYSTEM.md, the vault notice).

The worktrees modal (`worktrees-modal`, `960px`, in
`wb-worktrees-dialog.part.html`) opens from the `⋯` menu of a project row.
Under the head, a `.worktrees-bar` holds a [Segmented control](./segmented-control.md)
with the tabs Ralphy, Other and All, each with its count; the Other tab adds a
`.help-text` that says Ralphy does not remove these trees. Each
`.worktrees-row` is a grid: a 16px lucide icon by kind, the folder name in
`--text-strong` over one `--fs-xs` line in `--text-muted` (the folder that holds
it, its origin, its branch), a `.badge` for the state (`tone-gold` finished,
`tone-live` working or locked, `tone-warn` work that would be lost,
`tone-info` the main checkout), then Remove for an Agent worktree or a
copy-path `.head-act` for any other tree. An empty tab shows one centered
`.empty-note`. The foot's `.btn.accent` "Remove N finished" shows only when N
is above 0 and the tab is not Other. A removal of the ticked trees goes on
when the modal closes. While it runs, the modal shows a `.worktrees-progress`
line over the list (`Removing 5 of 17: <folder>…`), the rows still to remove
are dimmed (`.is-queued`), the name of the row being removed is in `--live`
(`.is-removing`), and every Remove button is off. At the end, a
[Toast](./toast.md) says how many trees were removed.

The two dialogs of the Containers tab are `min(440px, 96vw)` wide and at most
92% of the screen high, and their body scrolls.

**Removal** (`containers-removal-modal`, `wb-containers-removal.part.html`,
`containers/13-remove-container.png`, `containers/14-remove-project.png`), for
a container, a compose project, an image, a volume or a network. It opens from the
trash icon of its pane or of a project row. It is an
`alertdialog`. Its head is the title and the host and engine; one line says
what happens first, and a second one says when the containers of a project come from
different folders. Then:

- **The list:** one row for each object that goes or stays, a checkbox, the
  name and, on its own line under the name, one short note. A locked box is
  ticked when the object always goes (the target, or what goes with a ticked
  object). A box of an object that stays is [disabled and not
  checked](./checkbox-switch.md#states), its row is in `--text-muted`, and the
  note starts with "Stays:" and the reason. An anonymous volume has the note
  "No name. Its data is lost." while it is ticked. Every box is locked while the
  removal runs and after a failure.
- **Danger box** (`.containers-removal-data`): "Named volumes", with a
  `--danger` border and the line "The data of a removed volume is lost." It has
  each volume with a name, and each one with no name when its maker is not known;
  its note says so. No box in it is ticked when the dialog opens. When the dialog is of
  volumes, the box is for them, with the title "Volume" or "Volumes": they are ticked and
  locked, and the note has their size and age. With two volumes or more that have a name and a
  choice, `Remove all 2 named volumes` is first in the box, and ticks only those.
- **Many objects:** more than five of one kind are one line: `99 containers`, the first
  three names and `and 96 more`, and `Show all`, which opens the rows under it. Its
  checkbox ticks them all and has the [third state](./checkbox-switch.md#states). What
  stays, and a volume with a name, always have their own row; what stays is then first.
- **Summary** (`.containers-removal-summary`): `Will be removed: …`, made from the
  ticks, with the number of named volumes. It is between the body and the foot, so
  it is in view also when the list scrolls.
- **Foot:** a `.foot-note`, Cancel, and one `.btn.danger`: Remove, or Remove
  project. The focus starts on Cancel, so Enter removes nothing. Remove is
  disabled until the list is read, while the removal runs, and when the list
  has something that the page does not know.
- **Failure:** a line in `--danger`, no summary, and "Read again" in place of
  Remove: it reads a new list for a new confirmation.
- **One container, volume or network:** the dialog closes when its daemon begins, and the
  [removal lines](./container-row.md#the-removal-lines) say the rest. A project, an
  image, and a container of an older daemon keep the dialog open to the end.
- **Result:** when something stays, the dialog stays open, or opens again from `Show`
  with the title `What the removal left`: what is gone, each
  object that was kept with its reason and [More detail](./more-detail.md),
  and what may be gone. A volume that nobody confirmed and that is gone too has
  its own line in `--danger`; when such volumes could not be looked for, a line in
  `--warn` says it. Only Close is left, so a new removal starts from a new list.
  When all is gone, the dialog closes and a [Toast](./toast.md) is not needed. Closing the dialog during a removal does not stop it; a toast says the
  name and the counts, and the dialog shows the result once when it opens again
  for the same target.

**Pull** (`containers-pull-modal`, `wb-containers-pull.part.html`,
`containers/15-pull-image.png`): a [text field](./text-field.md) for the image,
one line that says if the name is valid, a select of the engine only when there
is more than one, one hint, and at the right Cancel and `.btn.accent` Pull. Spaces
around the name do not count. The chosen engine stays when a list does not have it.
Pull is disabled for a name that is not valid, when the engine does not answer and
when its program is missing, with a line that says which. Pull closes the dialog and opens a console.

## States

| State    | What the code does                                                                                                                                            |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Default  | Shown when the open flag named in `scrim()` is true                                                                                                           |
| Focus    | `scrim()` focuses the first control on open, keeps Tab and Shift+Tab inside the top modal, and gives focus back to the opener on close (`wb-modals-store.ts`) |
| Disabled | Not used on the modal. Its foot buttons are disabled instead                                                                                                  |
| Empty    | Per modal: for example `.move-empty` in `wb-move-dialog.part.html`                                                                                            |
| Error    | Per modal: a `.side-error` or `.move-error` line in the body                                                                                                  |
| Loading  | Per modal: a busy flag disables the primary button                                                                                                            |

## Files

- `styles/08-modals.css`: scaffold, `confirm-modal`, `prompt-modal`
- `styles/03-runs.css`: `run-modal`, `host-modal`
- `wb-modals-store.ts`: `scrim()`, `askConfirm()`, `askPrompt()`
- `wb-confirm-dialog.part.html`, `wb-prompt-dialog.part.html`, and 11 more
  `*-dialog.part.html` and panel parts

## Keyboard

See [Keyboard](./keyboard.md).
