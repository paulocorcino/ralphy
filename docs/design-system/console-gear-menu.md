# Console gear menu

The gear in the title bar of a console, and the menu under it. It holds the
acts that are not part of every moment of a console: Restart session and the
Always on switch.

Layer: pattern. Made of: a [button](./button.md) with an [icon](./icon.md),
a [dropdown menu](./dropdown.md), a [switch](./checkbox-switch.md).

## When to use it

- Use it for an act on one console that is rare or that asks a question
  first. An act used all the time stays a button in the title bar.
- The Consoles view has its own "Restart…" row in its row menu. It runs the
  same restart.

## Reference markup

The button, built in `wb-stage-chrome.ts`:

```ts
chromeButton("session-gear", "Console menu", "bi-gear");
```

The menu, built in `wb-console-gear.ts`, hangs under the button:

```html
<div class="dropdown console-gear-menu">
  <button class="menu-item"><i class="bi bi-arrow-clockwise"></i> Restart session</button>
  <label class="menu-item">
    <span>Always on</span>
    <span class="switch"><input type="checkbox" /><span class="switch-track"></span></span>
  </label>
  <div class="console-gear-hint">…</div>
</div>
```

## Items

- Restart session: asks first, as the Consoles view does.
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
| Popup, placeholder | The button is hidden: nothing can launch there              |

## Files

- `wb-stage-chrome.ts`: the button
- `wb-console-gear.ts`: the menu
- `styles/06-consoles.css`: `.session-gear`, `.console-gear-menu`
