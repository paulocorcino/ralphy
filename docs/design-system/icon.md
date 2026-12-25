# Icon

A small glyph before a label. Two icon libraries are in use today:
Bootstrap Icons (a font) and Lucide (inline SVG).

Layer: element (atom). Made of: no smaller part.

## When to use it

- Put an icon before the text of a [Button](./button.md), a menu row or a
  title. An icon alone needs a `title`, as `.modal-x` has.
- Use the file type icons of `devicon` only for files.
- Do not use an icon as the only sign of a state. Write the state too.

## Reference markup

Bootstrap Icons, from `wb-confirm-dialog.part.html`:

```html
<i class="bi bi-question-circle"></i>
```

Lucide, from `wb-consoles-tab-menus.part.html`, drawn by the `x-icon`
directive:

```html
<svg x-icon="'chevron-down'"></svg>
```

## Spacing

Measured in Chromium on 2026-11-14. No spacing of its own. The gap comes from the element around it.

## Modes

Measured sizes: 11.5 to 14.4px.

## The two libraries

| Library         | Markup                | Uses in parts | Since                 |
| --------------- | --------------------- | ------------- | --------------------- |
| Bootstrap Icons | `<i class="bi bi-…">` | 100           | The first page        |
| Lucide          | `<svg x-icon="'…'">`  | 55            | 2026-09-27 (`x-icon`) |

**A new icon is Lucide** (ADR-0035, amendment of 2026-11-14). A Bootstrap
icon moves to Lucide when its panel changes for other work, not in one
change.

**Ralphy draws its own icon only when no Lucide icon reads at the page's
size.** It is drawn in Lucide's style: a 24×24 `viewBox`, no fill, a
`currentColor` stroke 1.75 wide, round caps and joins. It goes in
`OWN_ICONS` in `wb-icon.ts`, in Lucide's node format, so the markup is
still `<svg x-icon="'…'">` and the output keeps `data-lucide` and the
`lucide lucide-<name>` classes. An own icon with a Lucide name replaces
Lucide's icon. A copy of each is in this folder:
`vault-icon.svg`, `gpu-icon.svg`.

**A brand logo is a `.brand-mark`.** The logo of an outside product
(Google Drive) is its Simple Icons SVG, vendored in
`vendor/simple-icons/` with its hash in `vendor/manifest.json`. CSS draws
it as a mask, so it takes the color of its text, at `1.05em`. Markup:
`<span class="brand-mark brand-google-drive"></span>`; each logo is one
`.brand-<name>` class that sets `--brand-mask`. An agent's logo is not a
brand mark: the roster sends it (`roster.rs`).

## Icons with one meaning

| Icon                  | Where                   | Meaning                               |
| --------------------- | ----------------------- | ------------------------------------- |
| Ralphy's own `vault`  | The FILES bar, a button | Opens the vault modal of the checkout |
| Ralphy's own `gpu`    | The load summary        | The row of a graphics card            |
| Lucide `cloud-upload` | The vault modal foot    | Sends a copy of the vault now         |

## States

| State   | What the code does                                          |
| ------- | ----------------------------------------------------------- |
| Default | `1.05em`, stroke width 1.75 for Lucide, color from its text |
| Others  | From the element around it                                  |

## Files

- `styles/01-base.css`: `[data-lucide]`, `[x-icon]` size
- `vendor/bootstrap-icons/`, `vendor/lucide.min.js`, `vendor/devicon/`
- `wb-icon.ts`: the `x-icon` directive and Ralphy's own icons (`OWN_ICONS`)
- `styles/11-appended.css`: `.brand-mark` and its `.brand-*` classes

## Keyboard

See [Keyboard](./keyboard.md). An icon takes no keys.
