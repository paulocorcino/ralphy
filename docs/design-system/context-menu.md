# Context menu

The menu that opens at the pointer on a right click. One element for the
whole page, `#ctxmenu.ctxmenu`; code writes its rows (`.ctx-item`).

Layer: component (molecule). Made of: rows with an [icon](./icon.md), separators.

## When to use it

- Use it for the acts on one thing under the pointer: a tab, a file.
- Use a [Dropdown menu](./dropdown.md) for acts behind a toolbar button.
- Never put an act only in a context menu: a phone has no right click.
  The same act is also on a button or in a dropdown.

## Reference markup

The container, from `index.html`:

```html
<div id="ctxmenu" class="ctxmenu"></div>
```

A row, built in `wb-tabs-store-menu.ts`:

```ts
b.className = "ctx-item" + (it.danger === true ? " danger" : "");
```

A separator is `<div class="ctx-sep">`. A row with a switch at its right is a
`.ctx-row` ([Console sleep row](./console-sleep-row.md)). A `.ctx-note` is one
line of text under a row: it is not a button.

## Spacing

Measured in Chromium on 2026-11-14. Menu: padding 4px, radius 6px. Row: padding 5.6px 8.8px, gap 8px, 28px high.

A `.ctx-note` starts where the label of its row starts: 2.1rem from the left
(the padding of the row, its icon and its gap).

## Modes

Rows are 28px high in every mode.

Contrast, measured: a row passes (8.5:1). A danger row is 4.52:1 since `--danger` became `#ce8174` (audit, D6).

## States

| State                 | What the code does                                                                                                     |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Default               | Fixed, `z-index: var(--z-ctxmenu)`, `--surface`, radius 6px, shadow. Row: the menu row, `0.82rem`; icon `--text-muted` |
| Hover                 | Row ground `--surface-hi`                                                                                              |
| Danger                | `.ctx-item.danger`: text and icon `--danger`                                                                           |
| Focus                 | The focus ring, drawn inside the row (offset -2px)                                                                     |
| Disabled              | `opacity: 0.4`, cursor `not-allowed`                                                                                   |
| Empty, error, loading | Not used                                                                                                               |

A click anywhere or a scroll hides it (`wireContextMenu` in
`wb-context-menu-touch.ts`).

On a touch screen, a finger held still for 500 ms on a tab or a file row
opens the menu, as a right click does. iOS fires no `contextmenu` on a hold,
so the page sends one; Android fires its own, and the page then sends none.

The row is the same rule as the [Dropdown menu](./dropdown.md) row
(`.menu-item`), in `styles/05-workspace.css`.

## Files

- `styles/04-canvas.css`: `.ctxmenu`, `.ctx-item`, `.ctx-sep`, `.ctx-note`
- `wb-context-menu-touch.ts`, `wb-tabs-store-menu.ts`

## Keyboard

Up and Down move between the enabled rows, Home and End go to the ends,
and Escape closes the menu and gives the focus back. See
[Keyboard](./keyboard.md).
