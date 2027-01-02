# ADE build guide

Read this before you change `crates/ralphy-daemon/assets/ui/`. It holds what
the code and the ADRs do not: the procedure for each vendored library, the
rules for touch input, and the rules a change to the page keeps. The UI gate
commands are in [AGENTS.md](../AGENTS.md). Traps for a browser test of the page
are in [TESTING-TRAPS.md](TESTING-TRAPS.md#the-ade-page-in-a-browser).

## Who owns each fact

| Fact | Owner |
| --- | --- |
| The contract between the page and the daemon: verbs, effect classes, the tree watch | [ADR-0036](adr/0036-workbench-daemon-integration-protocol.md) |
| Colours and type. The tokens are in `styles/01-base.css` `:root`; a new colour is an amendment | [ADR-0035](adr/0035-daemon-ui-visual-language.md) |
| The tabbed canvas, with the Consoles tab fixed | [ADR-0037](adr/0037-workbench-canvas-tabbed-workspace.md) |
| Desk layout and locks are daemon state | [ADR-0050](adr/0050-desk-layout-is-daemon-state.md) |
| The stage is a plane; fences; maximize | [ADR-0051](adr/0051-consoles-stage-plane-and-fences.md) |
| The Runs panel feed (the run snapshot) | [ADR-0047](adr/0047-run-state-snapshot-channel.md) |
| Which fact the page may show, and a failed read shows `—`, never `0` | [ADR-0070](adr/0070-the-workbench-shows-only-what-it-has-read.md) |
| UI text | [ADR-0065](adr/0065-the-workbench-written-voice.md) |
| How the assets are gated | [ADR-0057](adr/0057-the-workbench-asset-contract.md) |
| The intent of one module and the Ralphy sources it mirrors | the header comment of that `wb-*` file |
| TypeScript modules and the build of the served tree | [ADR-0075](adr/0075-the-workbench-script-is-written-in-typescript.md) |

## The seam: the page states intent, the daemon acts

A gesture (open, rename, delete, save, console-open, branch-switch,
setting-change) becomes one `workbench:action` event through `WB.emit(action,
detail)` (`createEmitter` in `wb-events.ts`). The page itself does not touch
the file system, git or an agent. `wb-daemon.ts` turns an action into a daemon
verb (`ACTION_TO_VERB`) and routes the daemon's pushes back into the page.

`WorkbenchActions` in `globals.d.ts` lists every action and its detail, and
`tsc` checks each `WB.emit` call against it. A popup window posts its actions
to the opener, which forwards only the names in that list (`forwardAction`).

An action name and its payload keys are a wire contract. Change both sides in
the same commit, or leave both unchanged.

## TypeScript modules

The page code is `.ts` ES modules. No first-party classic script is left:
`CLASSIC_SCRIPTS` in `crates/ralphy-daemon/src/tests/` is empty, and a
first-party `.js` file in `assets/ui/` fails that test. Only the vendored
libraries are classic scripts.

- **The build.** `build.rs` copies `assets/ui/` to `$OUT_DIR/ui`, and the
  binary embeds that copy. A `.ts` file is written as a `.js` file with its
  types replaced by spaces, so the browser shows the same lines and columns
  as the source. `tsconfig.json` and the `.d.ts` files are not served. A
  vendored file that gzip shrinks by a tenth or more moves to
  `$OUT_DIR/ui-gz` as its gzip body (`build/ui_gzip.rs`), so it is not in
  `UI`. Code and tests read an embedded file through `assets::embedded`,
  which knows both trees, or through `embedded_bytes` in the daemon tests.
- **The entry module.** Each page has one `<script type="module">` tag,
  after its vendored classic scripts: `main.ts` for `index.html`, and
  `<page>-main.ts` for each torn-off window page. No page has an inline
  script. `main.ts` imports the page's modules, creates the page instances,
  registers each Alpine component and the `x-icon` and `x-text` directives,
  and calls `Alpine.start()` once. A new module is imported by the module that uses
  it, not given a tag of its own.
- **Importing does nothing but define.** A module that does work for its
  page (listeners, a `fetch`, a timer, reading `location`) exports a
  `create<Name>(window, document, …)` factory that returns the instance, or a
  `wire<Name>(window, document)` function. The entry module calls it, in
  page order: the consoles first, then the daemon door, the file pane and the
  note cards, then `wire`, then `Alpine.start()`, then `WBConsole.boot()`.
  Each call starts with new state, so a test calls it again for each case.
- **Imports.** A module imports a sibling by its `.ts` name
  (`./wb-hosts.ts`); the build changes it to `.js`. A vendored ES module is
  imported by its own path under `./vendor/`, which the build keeps. A type is imported with
  `import type`, because the build cannot tell a type from a value. No
  `enum`, `namespace` or parameter property: the build only removes types.
- **Window names.** A module reads another module's export by `import`.
  A module sets a `window.WB*` name only while a reader outside the modules
  reads it there: the `index.html` markup, another page's code
  (`popup.WBViewer`), or a browser check. The page instances (`WB`,
  `WBConsole`, `WBDaemon`, `WBNotes`, `WBViewer`) are on `window` because
  the entry module creates them for its page; `globals.d.ts` types them.
  `MODULE_WINDOW_NAMES` in `crates/ralphy-daemon/src/tests/` lists every
  name a module may set.
- **Components.** `component(uses, data)` in `wb-alpine.ts` types the
  component's `this` from its `uses` list, against the type of the real
  `shell()` (`Shell` in `app.ts`). A component module exports its factory,
  and `main.ts` registers it under the name its `x-data` uses.
- **Data from outside.** A JSON reply of the daemon goes through `apiFetch`
  in `wb-api.ts`. `ApiRoutes` there lists each route once, with the type of
  its reply, and that type follows the route's handler in
  `crates/ralphy-daemon/src/routes/`. The daemon and the page ship in one
  build, so the reply is not checked at run time. A socket frame is read
  through `socketFrame` in the same module, for the same reason: a frame or
  a reply that a peer daemon wrote reaches the page only from a peer that
  speaks this daemon's peer protocol version. The same version means the
  same reply shapes: the test
  `peer_reply_types_are_pinned_to_the_protocol_version` in
  `crates/xtask/tests/ratchets/` pins the page types that read a peer's
  reply to `PEER_PROTOCOL_VERSION`. A change to one of those types raises
  the version (the default), or declares each new field optional and keeps
  the version; the commit says why. Any other data from outside
  (a message from another window, data from browser storage, an uploaded
  file) is `unknown`, and is narrowed right after it is read. Another
  window can be a page of another build: the daemon serves a popup's page
  when the popup opens.
- **Tests.** A test imports the `.ts` module. `ui-tests/harness.mjs` builds a
  module component from its export (`MODULE_COMPONENTS`).
- **Type check.** `tsc --noEmit -p crates/ralphy-daemon/assets/ui`, in the
  UI gate of [AGENTS.md](../AGENTS.md).
- **The markup holds bindings only.** An `.html` file has no comment except
  the part marker, and an Alpine attribute is one member read or one call. The
  logic lives in the TypeScript member: see [the amendment of
  ADR-0073](./adr/0073-the-workbench-script-is-cut-into-alpine-components.md#amendment-2026-11-15-the-markup-holds-bindings-only).

## The page head

These facts about the `<head>` of the ADE pages hold today. Read them before you change a tag there.

- The viewport has `interactive-widget=resizes-content` and no `maximum-scale`. Chrome on Android shrinks the
  layout for the keyboard, and pinch-zoom stays.
- The SVG icon is the source. The `.ico` answers the automatic `/favicon.ico` request.
- The manifest and `apple-touch-icon` offer the same 192px raster, because iOS reads only `apple-touch-icon` for the
  home screen. `icon-192.png` and `icon-512.png` are scalings of the 16px grid of `favicon.svg`.
- The iOS status bar style is `black`, not `black-translucent`, because the shell has no safe-area inset outside the
  full-screen console.
- The note editor stylesheet comes before the card stylesheet, because `13-notes.css` sets the `--crepe-*` tokens that
  theme it.
- Monaco's AMD loader installs a global `define`, so its script comes after every UMD vendor script.

## Vendored libraries

Every library is loaded from `assets/ui/vendor/`; the page loads nothing from a
CDN. The binary embeds and serves everything under `assets/ui/` except
`tsconfig.json` and `*.d.ts`, so another build input (a `package.json`, a
build script) lives outside that directory.

**The manifest.** `assets/ui/vendor/manifest.json` records each vendored
library: its name, npm package, version, source, and the SHA-256 of each of
its files. The test `vendored_files_match_the_manifest` recomputes every hash
and fails on a file that the manifest does not name. A library is updated by
hand and reviewed: the bump changes the files and the manifest in the same
commit. The daily `osv-scanner` job in `.github/workflows/security.yml` checks
the manifest's versions against the advisory databases (`cargo run -q -p xtask
-- vendor-lock <dir>/package-lock.json` writes the lockfile it reads; the file
must have that name). `vendor/**` is `-text` in `.gitattributes`, so a
checkout never changes the line endings of a hashed file.

**Load order.** `vendor/monaco/vs/loader.js` installs a global `define` with
`define.amd`. It must load AFTER every UMD library on the page (marked,
DOMPurify, mermaid, Wunderbaum, xterm and its addons). Otherwise they register
as anonymous AMD modules and never set their globals.

**A library that loads on first use.** A library of a file viewer is never
named by `index.html` (ADR-0091 D8). The viewer calls
`loadVendor("./vendor/<lib>/<file>.mjs")` from `wb-vendor-load.ts` the first
time a file of its kind opens. It imports each path once and shares the
promise. A failed import resolves to `{ ok: false, text }`, and the viewer
shows `text` in its pane; the next open tries again. To add such a library:

1. Put its files in `vendor/<lib>/` with its `LICENSE`, and give the module
   file the `.mjs` extension. The daemon serves `.mjs` as `text/javascript`
   and `.wasm` as `application/wasm`, both gzipped.
2. Record each file in the manifest, and give the library a section below.
3. Pass the path to `loadVendor` as a string. The build leaves a dynamic
   `import()` as it is, so the path is the served path.

### docx-preview (pinned `0.4.1`, with jszip `3.10.2`), built

The docx viewer (ADR-0091 D10, amendment of 2026-11-23). It is built, as
Crepe is, because it cannot be copied byte for byte: its ES module imports
`jszip` by its bare name, and its UMD build would register on the Monaco
loader's AMD `define`. The recipe in `crates/ralphy-daemon/vendor-build/docx-preview/`
(`npm ci && node build.mjs`, by hand) writes
`vendor/docx-preview/docx-preview.js`, one ES module, and the two licences.
Its first line names the pins; the test `vendored_docx_preview_states_its_recipe`
checks it. The bundle has no `eval`; its one `new Function` is jszip's
`setImmediate` shim, which runs only when it is given a string. Check both
again after a bump. `wb-viewer-docx.ts` passes `renderAltChunks: false`, so
HTML stored in a docx is never drawn, and writes the output through
`setSanitizedDocument` (`wb-html.ts`) into a shadow root.

### media-chrome (pinned `4.19.5`)

The controls of the media viewer. `vendor/media-chrome/media-chrome.mjs` is
`dist/iife/index.js` of the npm tarball, byte for byte: one file that defines
every `media-*` element. Imported as a module, its one top-level name
(`MediaChrome`) stays local, and the elements register on
`customElements`. The file has no `eval` and no `new Function`; check this
again after a bump. Its last line names a source map that is not vendored, so
the browser's developer tools show one missing file.

### SheetJS (pinned `0.20.3`)

The reader of xlsx and ods files, and the zip reader of the odt viewer
(ADR-0091, amendment of 2026-11-23). `vendor/sheetjs/` holds `xlsx.mjs` and
`LICENSE` of the tarball at `https://cdn.sheetjs.com/xlsx-0.20.3/`, byte for
byte. Take a bump from that site, not from npm: the `xlsx` package on npm
stopped at 0.18.5, which has known vulnerabilities. `xlsx.mjs` is one ES
module with no import (1.0 MB, 254 KB after gzip); `wb-sheet-read.ts` loads
it the first time a sheet or an odt opens. It has no `eval` and no `new
Function`; check this again after a bump. The odt reader opens the zip with
its exported `CFB` and reads `content.xml` with the browser's `DOMParser`
(`wb-odt.ts`).

### Tabulator (pinned `tabulator-tables` `6.7.1`)

The grid of the sheet viewer (ADR-0091 D11). `vendor/tabulator/` holds
`tabulator_esm.min.mjs`, `tabulator.min.css` and `LICENSE` of the npm tarball,
byte for byte; the `.mjs` name is the one the package gives its ESM build, and
the loader needs that extension. The viewer imports the core and registers
four modules only: `FilterModule`, `ResizeColumnsModule`, `FormatModule`
(it draws the
`plaintext` cells and the row numbers; without it Tabulator logs `Invalid
column definition option: formatter`) and `FrozenColumnsModule` (the row
numbers stay at the left). The grid draws only after `tabulator.min.css`
has loaded: drawn before, every column is as wide as the pane and every row
is cut. Never register `DownloadModule`:
the file viewer has no save (ADR-0091 D12). Nothing downloads a file from the
grid. Both files name a source map that is not vendored, so the developer
tools show one missing file.

### uPlot (pinned 1.6.32)

The charts of the Resources tab (ADR-0106 D2, ADR-0107). `vendor/uplot/`
holds `uPlot.esm.mjs`, `uPlot.min.css` and `LICENSE` of the npm tarball,
byte for byte. `uPlot.esm.mjs` is the tarball's `dist/uPlot.esm.js`: the
name changes because the loader needs `.mjs`. `wb-chart.ts` is the one
module that names the path: it loads the module and its stylesheet the
first time a chart is made, through `loadVendor`. No other module imports
uPlot, and the page never names it in `index.html`. The type is the part
`wb-chart.ts` uses (`UplotKit`) with a guard on the loaded module
(`isUplot`): the upstream `uPlot.d.ts` is not vendored, because the binary
embeds no `*.d.ts`. The file has no `eval`, no `new Function`, no
`innerHTML` and no source map; check this again after a bump.

### pdf.js (`pdfjs-dist` 6.5.438)

The PDF viewer. `vendor/pdfjs/` holds these parts of the npm tarball, byte for
byte: `build/pdf.min.mjs` (the core), `build/pdf.worker.min.mjs` (the worker),
`web/pdf_viewer.mjs`, `web/pdf_viewer.css` and `web/images/` (pages, the text
layer and the search; the CSS names each image, and the link check follows
it), `standard_fonts/` with its two font licenses, `wasm/openjpeg.wasm`,
`wasm/jbig2.wasm` and `wasm/qcms_bg.wasm` with their licenses, and
`LICENSE`.

Left out, and why:

- `build/pdf.sandbox.*`, `wasm/quickjs-eval.*`: the PDF script engine. The
  viewer runs with `enableScripting: false` (ADR-0091 D9).
- `cmaps/`: 1.5 MB for old CJK fonts that a PDF does not embed.
- `iccs/`, `image_decoders/`, `legacy/`, the source maps, and the plain
  (not minified) core and worker.
- `wasm/*_nowasm_fallback.js`: the browsers of the ADE run wasm.

The worker and the wasm files are not imported: pdf.js reads them from URLs
that the viewer gives it (`workerSrc`, `wasmUrl`, `standardFontDataUrl`), so
the asset graph test does not see them as imports. `pdf_viewer.mjs` reads the
core from `globalThis.pdfjsLib`, which the core sets when it loads: import the
core first.

### Monaco (pinned `0.56.0`)

Monaco is the one editor engine of the ADE. `vendor/monaco/vs/` is the
`min/vs/**` directory of the `monaco-editor@0.56.0` npm tarball (the minified
AMD build), with these exclusions:

| Excluded | Why |
| --- | --- |
| `language/**` | a second, 7.7 MB copy of the four LSP modes |
| `nls/**` | localizations |
| `*.d.ts`, `*.map` | types and sourcemaps |
| `assets/{css,html,json,ts}.worker-*.js` | the four language workers (8.8 MB, `ts.worker` alone 7.0 MB). Language services are out of scope, and `wb-monaco.ts` disables all four mode configurations at boot |

The embed-pin test `monaco_replaced_codemirror_in_the_embedded_ui`
(`crates/ralphy-daemon/src/tests/`) checks these rows by prefix.

- `assets/editor.worker-*.js` and `assets/editorWebWorkerMain-*.js` stay: they
  are the base editor worker. No page sets `globalThis.MonacoEnvironment`, so
  `vs/workers-*.js` falls through to `createWorker()`, which loads them. Keep
  `MonacoEnvironment.getWorkerUrl` unset: setting it sends the four remaining
  200-byte language-worker shims to the worker files that are not vendored.
- Keep every `basic-languages` grammar. They are chunks loaded on demand
  through a map inside `basic-languages/monaco.contribution.js`, so a deleted
  grammar stays registered and returns 404 on open. All ~90 are ~600 KB.
- 0.56 names its chunks by content hash (`editor-KLE6jdfb.js`). To bump Monaco,
  derive the file set again from the new tarball with the rules above; a diff
  of file names shows nothing useful.
- Measured at 0.56: 113 files, 5.31 MiB; the daemon crate's clean build grew
  8.5% (8.47s → 9.19s).
- A diff editor does not dispose its models. On every path, dispose both
  models before the editor: `m.original.dispose(); m.modified.dispose();
  ed.dispose()`.

### Crepe (pinned `7.26.0`), the one library that is built

The note card's editor is Milkdown Crepe, built lean into
`vendor/crepe/{crepe.js,crepe.css,LICENSE}` (779 KB + 22 KB, seven features,
no CodeMirror, no KaTeX). A tarball copy cannot reproduce it, so it has a
recipe in `crates/ralphy-daemon/vendor-build/crepe/`: `npm ci && node
build.mjs`, run by hand, never in CI. The first line of each output file names
the versions and the feature list; the test `vendored_crepe_states_its_recipe`
checks it. The lockfile pins its DOMPurify dependency to `3.5.1`.

### xterm (`@xterm/xterm` 6.0.0)

`vendor/xterm.js` and `xterm.css` are `@xterm/xterm` 6.0.0. The addons are
`@xterm/addon-fit` 0.11.0, `@xterm/addon-unicode11` 0.9.0,
`@xterm/addon-web-links` 0.12.0 and `@xterm/addon-webgl` 0.19.0, copied from
the `lib/` directory of each tarball under the old `xterm-addon-*.js` names.
The console turns on the Unicode 11 width table. xterm's default table
(Unicode 6) gives an emoji such as U+2705 one column, but an agent counts two,
so each later write on that line lands one column off. OSC 52 is written by hand in
`wb-console-paste.ts` (`term.parser.registerOscHandler(52, …)`) instead
of with `@xterm/addon-clipboard`.

The column count does not come from the fit addon: `fitGrid`
(`wb-console-fit.ts`) divides by the width of the character, which is the same
with both renderers. It reads `_core._charSizeService.width`, so check it after
a bump.

After a bump, check the four upstream behaviours the console depends on:
`parser.registerOscHandler`, `attachCustomKeyEventHandler`, the `contextmenu` →
`rightClickHandler` path (it moves the hidden textarea under the pointer with
the selection in it, so the browser's own **Copy** works over the WebGL
renderer), and the `copy` listener on the element.

### Wunderbaum

Wunderbaum (the file tree) was chosen because it has no jQuery.

- The `wunderbaum` class is on the host element itself, so theme selectors
  are compound: `.wb-host.wunderbaum`.
- A node has no `isFolder()`. Use `node.folder || node.children`.
- The tree is virtualized, so its host needs a real height. The flex-column
  chain in `styles/02-rail-sidebar.css` gives it one.
- When the tree loses focus it switches to its `--wb-*-grayscale` variables,
  whose defaults are near-white. The theme sets them to the same warm tone, so
  a selected row keeps its colour on blur.
- Monaco paints its own scrollbars. Colour them through
  `.monaco-scrollable-element > .scrollbar > .slider`; the
  `::-webkit-scrollbar` rules do not reach them.

### The others

`alpine`, `lucide`, `devicon`, `bootstrap-icons`, `marked`, `mermaid`,
`dompurify`, `qrcode` and `simple-icons` are single files or directories
copied from upstream, with no build step. DOMPurify is `3.5.1`; the manifest has the other versions.
Two files have a local change: `bootstrap-icons.min.css` keeps only the `woff2` font in its
`@font-face` list, and `devicon.min.css` keeps only the `woff` font, because
only those font files are vendored.

Alpine is the ES module build (`dist/module.esm.js` of the npm package,
vendored as `alpine.esm.js`). It does not start itself and sets no
global: `main.ts` imports it, sets `window.Alpine`, and starts it. The
vendored version is 3.17.5, and it bundles `@vue/reactivity` 3.5. Take
`dist/module.esm.js`, not `dist/module.esm.min.js`: in the alpinejs 3.14.x
tarballs the minified file was built from 3.13.10, so read the version
inside a new file before you vendor it. The test `vendored_alpine_is_the_manifest_version` compares
the version inside the file with the manifest.

`x-text` is our own directive (`wb-text.ts`), registered over the one of Alpine.
Alpine writes a new text node at each run, for the same text too, and WebKit then
scrolls a list inside a size container to its top. A page that starts Alpine
registers `textDirective`.
`alpine.esm.d.ts` next to it is ours: the types `main.ts` imports with
it. The build does not serve a `.d.ts` file, so the manifest does not list it.

## The console clipboard

The clipboard rules protect the operator from a remote agent.

- **Copy** is the browser's context-menu Copy (the xterm path above) or
  `Ctrl+Insert`. `Ctrl+Shift+C` opens the DevTools inspector on Chrome and Edge,
  and a page cannot take that key back.
- **Paste** is the native `Ctrl+V` into xterm's hidden textarea, or the key
  bar's paste key. The paste key is the ONE call to
  `navigator.clipboard.readText()`: inside the operator's tap (Safari allows
  the read only there), feeding `term.paste`. Both paths reach `term.onData`,
  so a watching window refuses a paste as it refuses a keystroke. Code that an
  agent can trigger never reads the clipboard; a Rust test counts the call
  sites. On an insecure origin the key is disabled (`pasteOffered`).
- **OSC 52** only writes, and it is refused in two cases: during the replay of
  the console history on attach (the replay is raw bytes, so an old copy would
  rewrite the clipboard on every reconnect, takeover and reattach), and in a
  watching window (the window that holds the baton owns the clipboard). Control
  characters (C0, DEL and C1) and a trailing newline are removed from the text, so a wrong paste
  cannot run a command.

`tests/browser/console/wb_console_clipboard.py` covers this end to end.

## Touch: tablets and phones

The ADE is used from iPads and Android tablets and phones.

### Rules for a new gesture or control

- **Listen to Pointer Events, not mouse events.** iOS sends mouse events only
  after a tap ends and never during a drag. Each handle takes
  `touch-action: none` (or the browser claims the first pixels as a scroll and
  fires `pointercancel`) and `-webkit-user-select` /
  `-webkit-touch-callout: none`. Track one `pointerId`.
- **A press becomes a drag only past `dragThreshold`** (4px for a mouse, 10px
  for anything else). Take the grab offset at `pointerdown`, so the first move
  covers the whole distance. A press that never becomes a drag saves nothing:
  the desk fold keeps the newest `ts`, so a saved tap would win over a real
  move made on another device.
- **Refuse on a lock.** A gesture that changes a rect checks
  `isLocked(win)` / `fenceLocked(id)`. Maximize, fullscreen and close still
  work on a locked console, because they do not change the rect.
- **Size for a finger.** Buttons are at least 44px and take
  `touch-action: manipulation` (this removes the 300ms wait for a double tap).
  Under `(any-pointer: coarse)` the resize bands are 26px at corners and 14px
  at edges.
- **Send keys through `sendInput`**, so a watching window refuses them.
- **Ask about space or about a finger, never about the device.**
  `wb-viewport.ts` owns both questions: `phoneLayout` (`PHONE_QUERY`, the
  viewport) and `touchInput` (`TOUCH_QUERY`, `any-pointer: coarse`). A
  stylesheet copies the query exactly; `ui-tests/wb-viewport.test.mjs` fails
  on a copy that differs, and on a touch rule that reads only the primary
  pointer. Which device the page runs on is a fact the daemon keeps for the
  audit log, not a layout input.

### Behaviour measured on devices

- **The finger scrolls the terminal.** xterm has no native scroller (it scrolls
  a synthetic viewport by transform), so a drag panned the whole page.
  `touch-action: none` on `.session-body` takes the drag back, and
  `touchScrollLines` turns it into `scrollLines`, with a `flingStep` glide. It
  is `none`, not `pinch-zoom`, because WebKit treats `pinch-zoom` as `auto`.
- **The drag has three owners** (`touchScrollTarget`): the application when it
  asked for mouse events (Claude Code and every full-screen TUI), arrow keys in
  the alternate buffer, and xterm's viewport otherwise. The application's
  share goes through xterm's own `wheel` listener, one line-mode `WheelEvent`
  per line. Scrolling the viewport under a TUI shows the app's old frames: an
  iPad report of "ghost text" was this.
- **Two fingers pan the canvas** (`touchGesture`), through the same scroll
  writes as the mouse pan. Under a maximized console two fingers do nothing.
- **The WebGL renderer is off on WebKit** (`prefersDomRenderer`): it draws
  scrolled rows twice on Safari and iPadOS (xterm.js #3357, #5816).
- **Fullscreen is not offered on WebKit** (`fullscreenOffered`): iOS leaves
  fullscreen when a text field takes focus, and the console focuses one on
  every tap. The PWA install (`display: standalone`) is the full-window mode
  on an iPad. `syncFullState` reads `document.fullscreenElement` every time,
  because a browser can leave fullscreen without telling the page.
- **The on-screen keyboard** (`keyboardInset`) publishes `--kb-inset` from
  `visualViewport` for maximized and fullscreen consoles. Chrome on Android
  does not need it: `interactive-widget=resizes-content` in the viewport meta
  shrinks the layout viewport.
- **On a phone, a maximized console hides the chrome** (`body.console-max`
  with the 560px media query in `01-base.css`). The gate is width, not pointer,
  so an iPad keeps its chrome.
- **A restored maximized console is raised last** (`raiseMaximized`), because
  windows are spawned in record order. A fixed `z-index` would block raising
  another window over it on purpose.
- **Resume.** A suspended tab comes back with dead sockets that still report
  OPEN; `visibilitychange` and `online` call `resumeAll`. The term is
  CONTEXT.md → *Resume*.

The pure rules are in their own modules: `wb-viewport.ts` (phone layout, touch
input), `wb-console-input.ts` (touch, keys, paste, font), `wb-console-session.ts`, `wb-desk-folds.ts` and `wb-geometry.ts`;
the dormancy watch and the GPU budget are `wb-console-gpu.ts`. Each is tested
in `ui-tests/<module>.test.mjs`, and the rules that need a whole console in
`ui-tests/wb-console.test.mjs`. The browser
checks are `tests/browser/console/wb_console_touch.py` and `tests/browser/console/wb_console_phone.py`.

## Kanban: the assignee scope is not applied yet

The board must show only the issues an AFK agent may act on: issues with no
assignee, plus, when `queue.assignee` is set, issues assigned to that login.
This is a union. It differs from `ralphy run --assignee`, which shows only that
login, and from the runner's default, which does not filter. `wb-kanban.ts`
does not apply it yet.

## Keep this guide current

Change a vendored library and its section here in the same commit. A decision
goes to an ADR, a test trap to TESTING-TRAPS.md, and the intent of a module to
its header comment.
