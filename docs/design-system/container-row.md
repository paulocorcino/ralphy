# Container rows

The list of the Containers tab: an engine row, a compose group row and a
container row, under the host header of the Projects sidebar. Classes
`.container-engine`, `.container-group` and `.container-row`.

Layer: component (molecule). Made of: [chip and badge](./chip-badge.md),
[icon](./icon.md), [more detail](./more-detail.md).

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
<button type="button" class="container-row" :class="rowClass(h, e, c)" @click="select(h, e, c)">
  <span class="container-dot" :class="c.dot"></span>
  <span class="container-name" x-text="c.name"></span>
  <span class="container-cpu">
    <span class="container-cpu-value" x-text="c.cpu"></span>
    <span class="container-cpu-spark" x-show="c.line" x-effect="drawSpark($el, c)" aria-hidden="true"></span>
  </span>
  <span class="container-memory" x-text="c.memory"></span>
  <span class="container-ports" x-text="c.ports"></span>
  <span class="container-status" :class="c.tone" x-text="c.status"></span>
</button>
```

## The rows

- **Engine row:** a chevron, the icon and name of the engine, the chip of its
  containers (`Linux` or `Windows`), the badges `experimental` and `limited`
  when they apply, and on the right its running count, CPUs and
  memory. A click folds the engine. Beside it, `.container-engine-info` is an
  `info` icon button: its title, and after a click a muted line under the row,
  give the versions: `Docker engine 25.0.3 · wslc 3.0.5.0`.
- **Reason line:** `.containers-reason` in `--warn`, under an engine that
  cannot be read or has no row to show. One short line, never an empty list.
  [More detail](./more-detail.md) beside it has the text of the engine.
- **Group row:** a chevron, the compose project with the chip `compose` and
  `4 / 4 running`, or `Single containers` with its count. A click folds it.
  A compose group has the trash icon (`.container-group-remove`) beside it,
  `Remove project…`.
- **Container row:** a dot, the name, CPU, memory, the published ports, and
  the status.
  A click opens its [detail pane](./detail-pane.md).
  An exited container shows its code and, in the words of the engine, when it
  ended: `Exited (1) · 2 days ago`. The title of the status gives when the
  container was made. Every name is text, never markup.
  A container that a removal takes (`.going`) is dimmed, and its status is
  `Removing…` in `--live`. Its pane offers no operation.

## The removal lines

`.containers-removing`, under the header of the tab and over the four lists, from
`wb-containers-removing.ts`. Every open page shows the same lines.

- **It runs:** the engine, `Removing 30 containers · 12 left`, and the button
  `Stop removing`. After a click it is disabled and says `Stopping…`.
- **It left something:** the engine, `28 removed, 2 kept`, the button `Show`, which opens
  the [removal dialog](./modal.md) with the reasons, and a close icon. Closing it
  closes it on every page.
- **All is gone:** no line. A page that saw the removal shows a [Toast](./toast.md):
  `Removed 30 containers.`

## The other lists

The header switches between four lists with a small
[segmented control](./segmented-control.md): `Containers 4`, `Images 5`,
`Volumes 3`, `Networks 3`. A number that an engine did not give in time is not
shown; it is never 0. The numbers of images, volumes and networks come after
the containers show, and an old number stays until the new one comes. Images and volumes have `All` and `Unused` beside it.
Images has the button `Pull image` above the list.
The mockups are [Images](./containers/06-images.png),
[Volumes](./containers/07-volumes.png) and
[Networks](./containers/08-networks.png).

**Object row** (`.containers-object-row`, in `wb-containers-objects.part.html`):
a name and three cells, under a header for the engine of one host, which is
`.env-group` with the engine at its end.

| List     | Name                             | Cells                                                                 |
| -------- | -------------------------------- | --------------------------------------------------------------------- |
| Images   | First tag, or `<none>`, `+1`     | Size, age, the containers as chips, or `Base of 2 images` or `Unused` |
| Volumes  | Name; a name of 64 digits is cut | Age, the containers as chips or the badge `Unused`, size or `—`       |
| Networks | Name                             | Age, the containers as chips or the badge `Unused`, subnets           |

- The name of an object that nothing uses is muted.
- After the name of a volume or a network, a chip names its compose project, and
  another one its driver when that is not `local` or `bridge`.
- **Groups:** the volumes and the networks are under `.container-group` rows that
  fold: `In use`, `Unused, with a name` and `Unused, no name`, or `In use`, `Unused`
  and `Made by the engine`. An empty group is not drawn. The oldest is first, not
  the largest: the sizes come later, and a row must not move under the pointer.
  The networks of an older daemon that nothing uses are under `Not in use, or made
  by the engine`.
- **Filter:** `All`, `In use` and `Unused` in the header, for the images only `All` and
  `Unused`. A network of the engine is in neither of the last two.
- A row that a removal takes is dimmed, and says `Removing…` in place of who uses it.
- The sizes of the volumes are read by themselves when the list first shows, and
  again after a Refresh. The list shows at once; under it a line names the engine
  it waits for.
- A click opens `.containers-object-detail`, a [detail pane](./detail-pane.md)
  with no tabs: the header, the facts, the layers of an image, and tables.
- Up to 480px of the tab, each container of a network is a
  [card](./card.md) in the pane: its name, then `IP`, `Aliases` and
  `Published` as a key and value list, with no sideways scroll.
- A list up to 560px keeps the name and one cell: the size, or the age of a
  network.

## Several rows

A row that can be ticked is in a `.containers-tick-line` with a
[checkbox](./checkbox-switch.md) `.containers-tick` before its button, in the free space at
the left. A click on the row still opens its pane. A container has one while no removal takes
it. A volume or a network has one only when it is unused and its daemon removes it.

- The checkbox shows under the pointer, with the focus, when it is ticked, and on every
  row while one is ticked (`.ticking` on the list). On a touch screen it always shows, at
  `opacity: 0.55`.
- The checkbox of a group ticks its rows. A click with Shift ticks the rows between, and
  none of a folded group. At most 100 are ticked: then the others are disabled, with the
  title `100 is the most at one time.`
- **Bar** (`.containers-bar.containers-several`, `wb-containers-several.part.html`): it takes
  the place of the filters while a row is ticked. The count, with the size of the volumes
  when each one is known; a `.btn` for each operation that the state of a ticked container
  offers, with its number (`Start 30`); `.btn.danger` `Remove 32…`; and `x` at the right,
  which clears the ticks. When the rows cannot be removed together, Remove is disabled and
  its title says why.
- **Lines** under the bar, with the look of the removal lines: `Restarting 4 of 9… Keep this
  page open.`, and at the end each container that the operation failed on, in `--danger`, with
  [More detail](./more-detail.md).

## The hosts

There is one host header for each daemon, in the order and with the names of
the Projects sidebar: two daemons of one environment show their names. A row, its selection and its fold belong to one host:
two hosts can have containers with the same name and ID.

| Host state     | Under the header                                                                             |
| -------------- | -------------------------------------------------------------------------------------------- |
| On             | Its engines. With no engine, beside other hosts: "No container engine was found."            |
| View off       | `.containers-reason`: "The containers view is off on this host."                             |
| No answer      | `.containers-reason`: "No answer: the list of this host is not shown."                       |
| Needs update   | `.containers-reason`: "Update Ralphy on this computer."                                      |
| Engine of two  | `.containers-elsewhere`, muted: "Docker Linux is shown under Windows 11."                    |

A host with no answer shows no count and no load. In their place,
`.containers-host-last` says how old its last list is (`Last list 4m ago`),
when the page had one. It never says that the host has no container.

## The load

- **CPU:** a percent of one core with one decimal (`150.0 %` is one core and a
  half), and a [Sparkline](../DESIGN-SYSTEM.md#sparkline) `.container-cpu-spark`
  of 2.25 × 1rem, `--text-muted` on `--border`, over the last five minutes.
  Its top is all the CPUs of the engine, so a container that uses 4 cores of
  8 is at half. It has no warning color: the number is not a share of the
  machine. A row off screen draws its line when it comes on screen.
- **Memory:** the amount, such as `212 MB` or `1.2 GB`.
- A container that does not run, or has no load sample yet, shows `—` and no
  line. So does each container of an engine that gives no load.
- **Host header:** `.containers-host-load`, the load of the machine as the
  header meter reads it (`CPU 18 % · Mem 3.1/31.9 GB`), never a sum of the
  containers. On a WSL host its title says `WSL virtual machine`.
- **Live mark:** `.containers-live`, at the right of the toolbar while the
  channel is open: a `--live` dot and `Live · 1 host`.

## States

| State     | What the code does                                                                  |
| --------- | ----------------------------------------------------------------------------------- |
| Running   | Dot `--live`                                                                        |
| Unhealthy | Dot `--warn`, status in `--warn`                                                    |
| Exited    | Code 0: hollow dot. Any other code: dot and status in `--danger`                    |
| Other     | Paused, created and the rest: hollow dot                                            |
| Selected  | `.selected`: `--chrome` ground and a `--console-text` line at the left              |
| Folded    | The chevron points right. A text filter opens every group, so a match is not hidden |
| Off       | The tab says the view is off, with the button "Open settings"                       |
| Narrow    | A list up to 560px leaves out the ports and the status; the dot keeps the state     |
| Phone     | A list up to 400px has narrower columns; the row still starts after its group       |

## Files

- `styles/15-containers.css`
- `wb-containers.part.html`, `wb-containers.ts`, `wb-containers-view.ts`
- `wb-containers-objects.part.html`, `wb-containers-object-detail.part.html`,
  `wb-containers-objects.ts`, `wb-containers-objects-view.ts`, `wb-containers-objects-groups.ts`,
  `wb-containers-object-detail.ts`, `wb-containers-object-pane.ts`, `wb-containers-sizes.ts`
- `wb-containers-several.part.html`, `wb-containers-several.ts`, `wb-containers-ticks.ts`,
  `wb-containers-ticks-store.ts`
