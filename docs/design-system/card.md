# Card

A bordered box that groups one setting or one fact with its title, a
state badge and its controls. Classes `.sec-card`, `.sec-card-head`,
`.sec-card-title`.

Layer: component (molecule). Made of: a title with an [icon](./icon.md), a [badge](./chip-badge.md), a [switch](./checkbox-switch.md), [help text](./status-text.md), [buttons](./button.md).

## When to use it

- Use it inside a modal body, for one item among a few that each have a
  title, a state and an act: the protections of the Security dialog.
- Use a settings row (`.set-row`, see [Text field](./text-field.md)) for a
  long list of plain values.
- A note card on the stage is not this component. It has its own tones
  (`--note-*`) and its own rules (ADR-0064).

## Reference markup

From `wb-security-dialog.part.html`:

```html
<div class="sec-card">
  <div class="sec-card-head">
    <span class="sec-card-title"><i class="bi bi-shield-lock"></i> …</span>
    <span class="sec-badge" :class="… ? 'on' : 'off'" x-text="…"></span>
    <label class="switch">…</label>
  </div>
  <p class="sec-note">…</p>
  <div class="sec-actions">…</div>
</div>
```

A card can hold rows (`.sec-row`): an icon, a title and one help line in
`.sec-row-text`, and at the right a state (`.sec-badge`) or a switch. Rows
stand under a `--border` line. A red line under the card that asked is
`.sec-note.sec-error`. The Login card starts with a two-value
[Segmented control](./segmented-control.md), "Off" and "On", over the same
gate as `require-login`. "On" with no authenticator app opens the setup
under it (`.totp-reveal`), and the code from the app turns the login on. The
rows of the app and the password show only while the login is on. The card
has no badge: the segment shows the state.

## Advanced part

The last item of the Security dialog is `.sec-advanced`: a `<details>`,
closed at first, with no box. Its `summary` is one word in `--text-muted` at
`--fs-sm`. It holds an act that almost nobody needs, such as "Replace
token…", with a title, one help line and the button. It shows no badge,
because there is nothing to set up. An act that cannot be undone asks first
with the confirm dialog ([Modal](./modal.md)).

## Spacing

Measured in Chromium on 2026-11-14. Padding 12.8px 14.4px, radius 8px. Title: 14.4px, gap 6.4px. Cards in a modal stand 12.8px apart.

## Modes

Wraps on a phone; nothing else changes.

## States

| State                                         | What the code does                                                                            |
| --------------------------------------------- | --------------------------------------------------------------------------------------------- |
| Default                                       | `--surface`, `--border`, radius `8px`, padding `0.8rem 0.9rem`                                |
| Title                                         | weight 600, `0.9rem`, icon in `--console-text`                                                |
| On, off                                       | Shown by the [badge](./chip-badge.md) and the [switch](./checkbox-switch.md), not by the card |
| Hover, focus, disabled, empty, error, loading | Not used                                                                                      |

## Files

- `styles/08-modals.css`: `.sec-card` and its parts
- `wb-security-dialog.part.html`

## Keyboard

See [Keyboard](./keyboard.md).
