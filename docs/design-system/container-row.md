# Container rows

The list of the Containers tab: an engine row, a compose group row and a
container row, under the host header of the Projects sidebar. Classes
`.container-engine`, `.container-group` and `.container-row`.

Layer: component (molecule). Made of: [chip and badge](./chip-badge.md),
[icon](./icon.md).

## When to use it

- Use these rows only for container engines and their containers.
- The host header is `.env-group` with the texts of the Projects sidebar.
  Do not draw another one.
- The mockup is [containers/01-containers-overview.png](./containers/01-containers-overview.png),
  the list on the left.

## Reference markup

From `wb-containers.part.html`:

```html
<button class="container-engine" :aria-expanded="opened(e.key)" @click="toggle(e.key)">…</button>
<button class="container-group" :aria-expanded="opened(g.key)" @click="toggle(g.key)">…</button>
<div class="container-row">
  <span class="container-dot" :class="c.dot"></span>
  <span class="container-name" x-text="c.name"></span>
  <span class="container-ports" x-text="c.ports"></span>
  <span class="container-status" :class="c.tone" x-text="c.status"></span>
</div>
```

## The rows

- **Engine row:** a chevron, the icon and name of the engine, the chip of its
  containers (`Linux` or `Windows`), the badges `experimental` and `limited`
  when they apply, and on the right its version, running count, CPUs and
  memory. A click folds the engine.
- **Reason line:** `.containers-reason` in `--warn`, under an engine that
  cannot be read or has no row to show. One short line, never an empty list.
- **Group row:** a chevron, the compose project with the chip `compose` and
  `4 / 4 running`, or `Single containers` with its count. A click folds it.
- **Container row:** a dot, the name, the published ports, and the status.
  An exited container shows its code and, in the words of the engine, when it
  ended: `Exited (1) · 2 days ago`. The title of the status gives when the
  container was made. Every name is text, never markup.

## States

| State     | What the code does                                                                  |
| --------- | ----------------------------------------------------------------------------------- |
| Running   | Dot `--live`                                                                        |
| Unhealthy | Dot `--warn`, status in `--warn`                                                    |
| Exited    | Code 0: hollow dot. Any other code: dot and status in `--danger`                    |
| Other     | Paused, created and the rest: hollow dot                                            |
| Folded    | The chevron points right. A text filter opens every group, so a match is not hidden |
| Off       | The tab says the view is off, with the button "Open settings"                       |

## Files

- `styles/15-containers.css`
- `wb-containers.part.html`, `wb-containers.ts`, `wb-containers-view.ts`
