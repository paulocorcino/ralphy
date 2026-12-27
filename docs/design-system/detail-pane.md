# Detail pane

What the list selects, beside the list: a header, tabs, and the content of
the tab. Class `.containers-detail`. It holds a key and value list, a masked
value and a log.

Layer: component (organism). Made of: [segmented control](./segmented-control.md),
[chip and badge](./chip-badge.md), [checkbox](./checkbox-switch.md),
[button](./button.md), [icon](./icon.md), [more detail](./more-detail.md).

## When to use it

- Use it for the one item that a list selected, when the list stays in view.
- Use a [Modal](./modal.md) for a task that stops the page.
- The mockups are [the pane](./containers/01-containers-overview.png),
  [Logs](./containers/02-containers-logs.png) and
  [the phone](./containers/10-phone-logs.png).

## Reference markup

From `wb-containers-detail.part.html`:

```html
<aside class="containers-detail" x-show="target">
  <header class="containers-detail-head">
    <button type="button" class="containers-detail-close" @click="back()" aria-label="Close">…</button>
    <span class="container-dot"></span>
    <strong class="containers-detail-name"></strong>
    <span class="badge"></span>
    <p class="containers-detail-place"></p>
    <div class="containers-detail-actions">
      <button type="button" class="btn containers-action" :disabled="working()"><svg x-icon="a.icon"></svg> <span>Stop</span></button>
      <button type="button" class="btn accent containers-shell" :disabled="shellOff()" :title="shell().reason">…</button>
    </div>
  </header>
  <div class="more-line" x-show="failure">
    <p class="containers-detail-error" role="alert" x-text="failure"></p>
    <span class="more-detail" x-effect="more($el, failureText)"></span>
  </div>
  <div class="more-line" x-show="ended">
    <p class="containers-detail-error containers-detail-ended" role="alert" x-text="ended"></p>
    <button type="button" class="btn containers-view-logs" @click="viewLogs()">View logs</button>
  </div>
  <div class="seg seg-sm containers-detail-tabs" role="tablist">…</div>
  <dl class="containers-kv"><div><dt>Image</dt><dd>postgres:17</dd></div></dl>
</aside>
```

## The parts

- **Header:** the state dot, the name, the badges of state and health, and on
  its own line the host, the engine, the compose project and the short ID.
- **Actions:** `.containers-detail-actions`, default buttons on the last line
  of the header, and only those that the state offers: Start, or Restart and
  Stop. A running container has Shell too, an accent button. When the program
  that opens the shell is missing, the button is disabled and its title names
  the program.
- **Tabs:** a segmented control with `role="tablist"`. Show only the tabs
  that exist.
- **Key and value list:** `.containers-kv`, the key in `--text-muted`, the
  value on the right. A long value wraps. The row `Ended` has the button
  `View logs` when the exit code is not 0.
- **Masked value:** eight dots, `••••••••`, whatever the length of the value.
  A name with no value shows `—`.
- **Log:** `.containers-log`, on `--window-bg`, the lines as text nodes. A
  line of an error is in `--danger`. Above it: `All` and `Errors`, the
  checkboxes `Follow` and `Time`, and the number of lines. With `Errors` on,
  one line says which lines it keeps.

## States

| State   | What the code does                                                                                                                  |
| ------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Loading | One note: `Reading the container…`                                                                                                  |
| Removed | One note: `This container was removed.`, under the name                                                                             |
| Error   | One note says why the container or its log cannot be read; [More detail](./more-detail.md) has the text of the engine               |
| Working | All the buttons are disabled, and the one that runs says so: `Stopping…`                                                            |
| Failed  | One line in `--danger` under the header, until the next operation or item; [More detail](./more-detail.md) beside it                |
| Ended   | After a Start or Restart, `The container stopped with code 1.` on that line, with `View logs`; not after a Stop, and not for code 0 |
| Follow  | The log scrolls with new lines; scrolling up stops it, the end starts it                                                            |
| Narrow  | Up to 700px of the tab the pane covers the list, and Close is a back arrow                                                          |

## Keyboard

Every control is a native button or checkbox. The pane adds no shortcut.

## Files

- `styles/16-containers-detail.css`
- `wb-containers-detail.part.html`, `wb-containers-detail.ts`, `wb-containers-facts.ts`, `wb-containers-actions.ts`,
  `wb-containers-logs.ts`, `wb-containers-log-lines.ts`
