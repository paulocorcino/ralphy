# Console sleep row

The row of an agent console's menu that holds Sleep or Wake at its left and
the Always on switch at its right. Sleep and Wake are the words the operator
reads for Deactivate and Continue: the code and the CLI keep those.

Layer: pattern. Made of: a [context menu](./context-menu.md) row with an
[icon](./icon.md), and a [switch](./checkbox-switch.md).

## When to use it

- It is in the row menu of the [Consoles view](./consoles-view.md), between
  Start new and Close. A right click on the title bar of a console opens the
  same menu, so a console of another project has it too.
- Only an agent console has it. A free console has no Sleep and no Always on.

## Reference markup

Built by `renderMenu` in `wb-tabs-store-menu.ts`, for an item with a `toggle`:

```html
<div class="ctx-row">
  <button class="ctx-item" title="…"><i class="bi bi-moon"></i><span>Sleep</span></button>
  <label class="ctx-switch" title="…">Always on
    <span class="switch"><input type="checkbox" /><span class="switch-track"></span></span>
  </label>
</div>
<div class="ctx-note">Sleeps by itself in 12 min</div>
```

## Items

- Sleep: ends the processes of the console and keeps its conversation. It
  reads "Sleep…" and asks first ("Put this console to sleep?") when the
  conversation cannot continue (the agent cannot, or no message was sent
  yet), when the agent works or waits, when work processes run, when it has a
  scheduled task, or when the state of the agent is not known.
- Wake: takes the place of Sleep on a console that sleeps and can continue.
  It does what a click on its [veil](./console-veil.md) does.
- Always on: follows the desk record of the console and writes it at once.
  The menu stays open and is painted again.
- Note: one line under the row while the automatic sleep is on. It says when
  the daemon puts the console to sleep ("Sleeps by itself in 12 min"), or the
  first thing that holds it ("Stays awake: it has a scheduled task").

## States

| State                         | What the code does                                         |
| ----------------------------- | ---------------------------------------------------------- |
| Runs                          | Sleep, and the switch                                      |
| Always on                     | Sleep disabled: "Turn Always on off first."                |
| Starting                      | Sleep disabled: "The console is still starting."           |
| Watched from this window      | Sleep disabled: "Another window uses this console."        |
| Asleep, can continue          | Wake, and the switch                                       |
| Stopped, cannot continue      | Sleep disabled: "This console does not run."               |
| Console of another machine    | Sleep asks that machine; the switch is disabled, with why  |

## Files

- `wb-console-sleep.ts`: the row and its switch
- `wb-console-deactivate.ts`: the Sleep item, its question and its request
- `wb-automatic-sleep.ts`: the words of the note, and the Settings section
- `styles/04-canvas.css`: `.ctx-row`, `.ctx-switch`, `.ctx-note`
