# Console veil

The last screen of a console that does not run, shown as text under a grey,
translucent layer. A click in it starts the console. It has no cursor, no
button and no fixed text: a short hint shows on hover.

Layer: pattern. Made of: a `<pre>` with the screen's text, a grey layer, and
one line of [status text](./status-text.md).

## When to use it

- Use it on a console placeholder when the daemon saved the console's screen.
  An agent console that ends by itself becomes such a placeholder.
  With no saved screen, the placeholder shows its sentence and its button.
- Do not use it for a console that runs. A console that starts keeps the veil
  until its session opens.

## Tokens

| Token             | Value                    | Use                                              |
| ----------------- | ------------------------ | ------------------------------------------------ |
| `--veil-bg`       | `rgba(36, 32, 28, 0.55)` | The grey layer over a screen                     |
| `--veil-bg-ended` | `rgba(36, 32, 28, 0.72)` | The stronger layer: the session cannot come back |

The tokens are on `:root` in `styles/06-consoles.css`, beside the veil.

## Reference markup

Built in `wb-console-veil.ts`, inside `.session-body`:

```html
<div class="console-veil ended">
  <pre class="console-veil-screen">…</pre>
  <span class="console-veil-hint">The session ended. Click to start a new one.</span>
</div>
```

## States

| State    | What the code does                                                             |
| -------- | ------------------------------------------------------------------------------ |
| Default  | The screen under the layer; the hint is hidden                                 |
| Hover    | The hint shows                                                                 |
| Continue | No `.ended`: the hint says a click continues the conversation                  |
| Ended    | `.ended`: the stronger layer, and the hint says the session ended              |
| Starting | `.starting`: after a click, the hint "Starting…" shows until the session opens |

## Files

- `wb-console-veil.ts`: the veil, the screen read and the hints
- `wb-console-placeholder.ts`: puts the veil up, names its button Continue or
  Start new as this daemon says, and starts the console on a click
- `styles/06-consoles.css`: `--veil-bg`, `--veil-bg-ended`, `.console-veil`
