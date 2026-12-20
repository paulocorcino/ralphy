# Motion preview for the ADE

Run `node mocks/motion/build.mjs` from the repository root with Node 22.18 or later.
Open `target/ralphy-motion.html` in a browser. This one file works offline.
Rebuild it after changing the ADE or the preview. The build also writes
`target/ralphy-motion.ade.html` for the controls in `mocks/motion.html`.

The preview loads the HTML parts, styles, TypeScript modules, icons, fonts and
editor from `crates/ralphy-daemon/assets/ui/` in this checkout. It does not
use the older workbench mock. The preview controls sit outside the ADE.

## How to compare

- Let the tour play once or choose one of the eight scenes.
- Switch between **Current** and **Proposed**. Use the replay button on
  the right to repeat the selected scene. The arrow beside Next restarts
  the full tour.
- Choose **0.25×** to inspect a transition, or **Off** for instant changes.
  With reduced motion enabled, the tour starts paused and motion is off.
- Click, type or scroll inside the ADE to explore it yourself. Playing again
  restores the sample project. Changes last only in this preview.

## Motion rules

| Change | Time | What moves |
| --- | ---: | --- |
| Hover, press, dismissal | 120 ms | Change the control color or fade out the surface. Keep its hit area fixed. |
| Focus, menu, file tree, notification | 160 ms | Change the border or reveal the new group together. A menu moves 4 px from its button. |
| Panel, dialog, tab, console | 220 ms | Reveal the destination. Move a panel 12 px, a dialog 6 px or the tab marker between labels. Fit a terminal once. |
| Issue changes column or a run advances | 280 ms | Connect the previous location and the new one once. Keep the rest of the workspace still. |

A console keeps its text at the same scale. A new attention request changes
the badge once. The active issue has a steady highlight. The proposed easing
is `cubic-bezier(.2, .78, .24, 1)` on entry and `cubic-bezier(.4, 0, .8, .45)`
on dismissal. The ADE keeps its existing colors, type and layout.

## Scope

Atlas, its files, the console output and the requests are examples.
The sandboxed frame uses in-memory responses for the tour. No daemon,
real repository, agent, terminal command or system notification is involved.
The real ADE exposes other controls too. Operations outside the examples,
such as saving files, changing server settings or opening a detached window,
are outside the preview.

`motion.css` and `effects.ts` hold the proposal. `scenes.ts` drives the tour.
`sample.ts`, `desk.ts` and `fixture.ts` supply the sample project and events.
The generator and the preview do not change the shipped ADE.
