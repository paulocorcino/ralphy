# More detail

The full text of a container engine about an error, behind a button beside
the short cause. Class `.more-line`.

Layer: component (molecule). Made of: a line of text and a
[button](./button.md).

## When to use it

- Use it beside a short cause, when the engine or its program said more: a
  path, a port, an address.
- With no text there is no button.
- Do not use it for an error of Ralphy: its text has the cause and the
  remedy.

## Reference markup

From `wb-containers-detail.part.html`. `wb-more-detail.ts` fills
`.more-detail` with the button and the text:

```html
<div class="more-line" x-show="failure">
  <p class="containers-detail-error" role="alert" x-text="failure"></p>
  <span class="more-detail" x-effect="more($el, failureText)"></span>
</div>
```

## The parts

- **Cause:** one short line, in the color of its place.
- **Button:** `.btn`, `More detail`, on the same line. It wraps under the
  cause when the line is full.
- **Text:** `.more-detail-text`, under both and as wide as they are, in the
  font of code on `--window-bg`. It keeps its line breaks and wraps. The user
  can select it. From 12rem on it scrolls.

## States

| State  | What the code does                                             |
| ------ | -------------------------------------------------------------- |
| Closed | `More detail`, `aria-expanded="false"`                         |
| Open   | `Less detail`, `aria-expanded="true"`, the text shows          |
| Empty  | No button                                                      |
| Other  | A new text closes it; the same text read again keeps it as is  |

## The security rule

The text comes from an engine, so the page writes it as a text node, never as
markup. It is in no log and in no stored file.

## Keyboard

A native button. It adds no shortcut.

## Files

- `styles/15-containers.css`
- `wb-more-detail.ts`; used in `wb-containers-detail.part.html`,
  `wb-containers.part.html` and `wb-console-ephemeral.ts`
