# Console gear menu

The gear in the title bar of a console, and the menu under it. It holds the
acts that are not part of every moment of a console: Start new, Deactivate
and the Always on switch.

Layer: pattern. Made of: a [button](./button.md) with an [icon](./icon.md),
a [dropdown menu](./dropdown.md), a [switch](./checkbox-switch.md).

## When to use it

- Use it for an act on one console that is rare or that asks a question
  first. An act used all the time stays a button in the title bar.
- The Consoles view has its own "Start new…" and "Deactivate" rows in its row
  menu. They run the same acts.

## Reference markup

The button, built in `wb-stage-chrome.ts`:

```ts
chromeButton("session-gear", "Console menu", "bi-gear");
```

The menu, built in `wb-console-gear.ts`, hangs under the button:

```html
<div class="dropdown console-gear-menu">
  <button class="menu-item"><i class="bi bi-arrow-clockwise"></i> Start new</button>
  <button class="menu-item" title="…"><i class="bi bi-pause-circle"></i> Deactivate</button>
  <label class="menu-item">
    <span>Always on</span>
    <span class="switch"><input type="checkbox" /><span class="switch-track"></span></span>
  </label>
  <div class="console-gear-hint">…</div>
</div>
```

## Items

- Start new: asks first, as the Consoles view does. An agent console starts a
  new conversation in the same window.
- Deactivate: ends the processes of an agent console and keeps its
  conversation, so a click on the console continues it. Its title says so,
  and says that text not sent is lost. It reads "Deactivate…" and asks first
  when the agent works or waits, when work processes run, or when the state
  of the agent is not known. It is disabled, with the reason as its title,
  for an agent that cannot continue its conversation and for a console that
  still starts. It is not shown for an Always on console, a free console, or
  in a window that only watches the console. A console of another machine
  asks the daemon of that machine.
- Always on: a switch that follows the record of the console and writes it at
  once. It keeps the console running when nobody has it open.
- A console that runs on another machine shows the switch disabled, with the
  hint "This console runs on another machine; it starts when you open it."
  A free console of a WSL peer runs on this computer, so its switch is on offer.

## States

| State              | What the code does                                          |
| ------------------ | ----------------------------------------------------------- |
| Default            | A `bi-gear` button in `.session-actions`, neutral           |
| Open               | The menu under the button; Escape or a press outside closes |
| Switch on          | The checkbox is checked, from the desk record               |
| Peer console       | Switch disabled, the hint line shown                        |
| Deactivate blocked | The item is disabled; its title gives the reason            |
| Popup, placeholder | The button is hidden: nothing can launch there              |

## Files

- `wb-stage-chrome.ts`: the button
- `wb-console-gear.ts`: the menu
- `wb-console-deactivate.ts`: the Deactivate item, its question and its request
- `styles/06-consoles.css`: `.session-gear`, `.console-gear-menu`
