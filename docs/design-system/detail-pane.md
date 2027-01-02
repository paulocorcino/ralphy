# Detail pane

What the list selects, beside the list: a header, tabs, and the content of
the tab. Class `.containers-detail`. It holds a key and value list, a masked
value and a log.

Layer: component (organism). Made of: [segmented control](./segmented-control.md),
[chip and badge](./chip-badge.md), [checkbox](./checkbox-switch.md),
[button](./button.md), [icon](./icon.md), [more detail](./more-detail.md),
[card](./card.md).

## When to use it

- Use it for the one item that a list selected, when the list stays in view.
- Use a [Modal](./modal.md) for a task that stops the page.
- The mockups are [the pane](./containers/01-containers-overview.png),
  [Logs](./containers/02-containers-logs.png),
  [Origin](./containers/04-containers-origin.png),
  [a rebuilt Origin](./containers/12-origin-rebuilt.png),
  [Network](./containers/05-containers-network.png) and
  [the phone](./containers/10-phone-logs.png).

## Reference markup

From `wb-containers-detail.part.html`:

```html
<aside class="containers-detail" x-show="target">
  <header class="containers-detail-head">
    <button type="button" class="containers-detail-close" @click="back()" aria-label="Close">
      …
    </button>
    <span class="container-dot"></span>
    <strong class="containers-detail-name"></strong>
    <span class="badge"></span>
    <p class="containers-detail-place"></p>
    <div class="containers-detail-actions">
      <button type="button" class="head-act containers-action" title="Stop" aria-label="Stop">
        <svg x-icon="a.icon"></svg>
      </button>
      <button
        type="button"
        class="btn accent containers-shell"
        :disabled="shellOff()"
        :title="shell().reason"
      >
        …
      </button>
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
  <dl class="containers-kv">
    <div>
      <dt>Image</dt>
      <dd>postgres:17</dd>
    </div>
  </dl>
</aside>
```

## The parts

- **Header:** the state dot, the name, the badges of state and health, and on
  its own line the host, the engine, the compose project and the short ID.
- **Expand:** `.containers-detail-wide`, beside Close. The pane covers the
  list at the full width of the tab, and the button then says `Show the list`.
  Close brings the list back. Up to 700px of the tab there is no such button.
- **Actions:** `.containers-detail-actions`, on the last line
  of the header, and only those that the state offers: Start, or Restart and
  Stop, as icon buttons. A running container has Shell too, an accent button. When the program
  that opens the shell is missing, the button is disabled and its title names
  the program. `Open :8080` is a link for the first published port that a
  browser on this page can open: the rule of the Ports sub-tab of Resources.
  The last one is the trash icon, `Remove…`. A volume and a network have it too; one
  in use is disabled and its title names the containers, and a network that the engine
  made has none. An image pane has two icons,
  `Pull again` and the trash, which is disabled while a container uses the
  image, with the names in its title. Every trash icon of an engine is disabled while
  a removal runs on it: `A removal is running on this engine.`
- **Tabs:** a segmented control with `role="tablist"`. Show only the tabs
  that exist.
- **Key and value list:** `.containers-kv`, the key in `--text-muted`, the
  value on the right. A long value wraps. The row `Ended` has the button
  `View logs` when the exit code is not 0. The row `Stop` is there only for a
  container that its engine removes then: `Removed when it stops`.
- **Text of a program:** the command, the environment, the labels, the mounts, a block of
  `.containers-code`, the layers of an image and the changed files keep their own
  lines. No line wraps, and each block scrolls sideways by itself.
- **Masked value:** eight dots, `••••••••`, whatever the length of the value.
  A name with no value shows `—`. The eye icon `Show values` on Overview asks for the
  values of one container and `Hide values` takes its place. They go when the
  container, the tab, the page's visibility or the pane changes, and are
  written as text nodes.
- **Origin card:** a [card](./card.md), `.sec-card`, in the pane: a title with
  an icon, a badge that says what the card is (`In project FinCal`,
  `Rebuilt · approximate`), then rows, a text block or a list. A text that
  was rebuilt has a `Copy` icon and no `Open`: it is no file. A block of
  text is `.containers-code`. The run command says for which shell its quotes
  are, `For PowerShell` or `For a POSIX shell`, beside its badge.
- **Lost line:** a line of a rebuilt file that lost its source,
  `.containers-lost`: `--warn`, a dotted underline and a warning icon. One
  line above the block says what the mark means.
- **Stats:** the [Stats tiles](../DESIGN-SYSTEM.md#stats-tile), then a
  [card](./card.md) `Last 5 minutes` with a
  [Time chart](../DESIGN-SYSTEM.md#time-chart) 220px high, CPU on the left
  scale and memory on the right one, and one line that says how often the
  load is read. An engine that gives no load and a container with no sample
  yet show one note in their place. A container that stops keeps the lines it
  has, under the note `The container is not running.`; its tiles show a dash
  and the last line goes. With no line kept, only the note shows.
- **Network:** tables as the mounts table, `.containers-mounts`, and the
  containers it reaches as [badges](./chip-badge.md). A published port has
  the icon `Copy address`, and `Open` beside it when a browser of this computer can open
  it and the container runs. A port that the engine has not chosen yet has no
  row. A port that Windows chose has a row with `Windows chose the port` and
  neither button. A neighbor that the list no longer shows as running goes at
  once, and a new one shows after a Refresh or a change of the container itself.
  Up to 480px of the tab a table scrolls sideways.
- **Log:** `.containers-log`, on `--window-bg`, the lines as text nodes. A
  line of an error is in `--danger`. Above it: `All` and `Errors`, the
  checkboxes `Follow`, `Time` and `Wrap`, and the number of lines. A long line does
  not wrap and the box scrolls sideways, until `Wrap` is on; the reader stays at the
  same line. With `Errors` on,
  one line says which lines it keeps. It fills the rest of the pane, 16rem or
  more, and scrolls in its own box.
- **Log search:** `.containers-logs-find`, on the line of the filters: a
  [text field](./text-field.md) `Search these lines`, the place of the match
  (`3 of 17`, `No match`), and two `.head-act` arrows. It looks in the lines that
  show, in any case. The words are on `--console-text`, and the current line is on
  `--console-bg` with a gold line at its left. A search turns `Follow` off.
- **New lines:** `.containers-logs-news`, a `.btn` over the end of the log, with
  the number of lines that came since the reader scrolled up (`12 new lines ↓`). It
  goes to the end and turns `Follow` on.
- **Load earlier lines:** the `history` icon button after the number of lines, when the log has 500
  or more. It reads the log again from up to 5,000 lines back, is disabled
  until they are there, keeps the reader at the same line, and then goes.

## Icon buttons

In the header of a pane every action is a `.head-act` with a Lucide icon. Its
`title` and `aria-label` hold the words. The one that removes something is the
last one, always `trash-2`, with `.danger`: `--danger` under the pointer. A
button keeps its text only when the text gives a fact (`Open :8080`), or when it
is the main action of its place (`Shell`, `Pull image`). The buttons of a dialog
always have text.

## States

| State   | What the code does                                                                                                                  |
| ------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Loading | One note: `Reading the container…`                                                                                                  |
| Removed | One note: `This container was removed.`, under the name; also after a Stop that removes it, which is no error                       |
| Error   | One note says why the container or its log cannot be read; [More detail](./more-detail.md) has the text of the engine               |
| Working | All the buttons are disabled, and the one that runs has words beside its icon: `Stopping…`                                          |
| Failed  | One line in `--danger` under the header, until the next operation or item; [More detail](./more-detail.md) beside it                |
| Ended   | After a Start or Restart, `The container stopped with code 1.` on that line, with `View logs`; not after a Stop, and not for code 0 |
| Follow  | The log scrolls with new lines; scrolling up stops it, the end starts it                                                            |
| Refused | `Show values` over a plain connection: `The values are not shown over this connection.`                                             |
| Narrow  | Up to 700px of the tab the pane covers the list, and Close is a back arrow                                                          |

## Keyboard

Every control is a native button, checkbox or field. In the log search, Enter goes
to the next match, Shift+Enter to the one before, and Escape clears the field.

## Files

- `styles/16-containers-detail.css`
- `styles/17-containers-logs.css`
- `wb-containers-detail.part.html`, `wb-containers-detail.ts`, `wb-containers-facts.ts`, `wb-containers-actions.ts`,
  `wb-containers-logs.ts`, `wb-containers-log-lines.ts`,
  `wb-containers-log-search.ts`, `wb-containers-log-earlier.ts`, `wb-containers-origin.ts`,
  `wb-containers-network.ts`, `wb-containers-reveal.ts`, `wb-port-action.ts`
