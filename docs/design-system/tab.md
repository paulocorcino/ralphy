# Tab

One entry of the tab bar above the canvas. Classes `.tabbar`, `.tabstrip`,
`.tab`. Index 0 is the fixed Consoles tab; the others are open files.

Layer: component (molecule). Made of: an [icon](./icon.md), a title, a close button.

## When to use it

- Use it only in the canvas tab bar, for a file or a console opened in its
  own tab.
- Use a [Segmented control](./segmented-control.md) with `role="tablist"`
  for tabs inside a modal or a panel.

## Reference markup

From `index.html`:

```html
<div class="tab"
     :class="{ active: …, pinned: …, fixed: !t.closable }"
     @click="$store.tabs.activate(t.id)"
     @auxclick.prevent="$event.button === 1 && t.closable && $store.tabs.closeTab(t.id)"
     @contextmenu.prevent="$store.tabs.showTabMenu($event.clientX, $event.clientY, t)"
     :title="t.path || t.title">
  <i class="tab-ic" :class="t.icon"></i>
  <span class="tab-title" x-text="t.title"></span>
  <i class="tab-pin bi bi-pin-angle-fill" x-show="…"></i>
  <button class="tab-close" x-show="t.closable"
          @click.stop="$store.tabs.closeTab(t.id)" title="Close">
    <i class="bi bi-x"></i>
  </button>
</div>
```

## Spacing

Measured in Chromium on 2026-11-14. Padding 0 8px 0 11.2px, gap 6.4px, 39px high. The close button is 16 × 16px.

## Modes

The close button is 16 × 16px in every mode. The same size on touch, on purpose (audit, D7).

## Variants and states

| State                           | What the code does                                                                                                                 |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Default                         | `--chrome`, `--text-muted`, `0.8rem`, at most 220px, title cut with an ellipsis                                                    |
| Hover                           | `--surface`                                                                                                                        |
| Active                          | `--bg` ground, `--text`, a 2px gold line at the top                                                                                |
| Pinned                          | A gold pin icon and a 2px gold line at the bottom                                                                                  |
| Fixed                           | No close button                                                                                                                    |
| Shell in a container            | The title is `<container> · shell`                                                                                                 |
| Focus                           | The tab is in the Tab order (`tabindex="0"`, `role="tab"`). Enter or Space opens it. Its close and `+` buttons show the focus ring |
| Disabled, empty, error, loading | Not used                                                                                                                           |

The tab of a shell holds that one console. It has no restart and no place on the
canvas, and the browser does not store it. Closing the tab ends the shell. A page
that loads while the shell runs shows its tab again, and does not bring it to the
front.

A middle click closes a closable tab. A right click opens the
[Context menu](./context-menu.md).

## Files

- `styles/05-workspace.css`: `.tab` and its parts
- `index.html`: the tab bar markup
- `wb-tabs-store.ts`, `wb-tabs-store-close.ts`, `wb-tabs-store-menu.ts`: open,
  close, the menu
- `wb-console-ephemeral.ts`: the tab of a shell

## Keyboard

See [Keyboard](./keyboard.md).
