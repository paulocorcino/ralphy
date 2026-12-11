// A vendored library of a viewer loads the first time a file of its kind
// opens, never at page start (ADR-0091 D8). A classic script (mermaid, Crepe)
// loads the same way, as a `<script>` element.
import { devError } from "./wb-log.ts";

/** The outcome of a load: the module, or the text the viewer shows instead. */
export type VendorLoad = { ok: true; module: unknown } | { ok: false; text: string };

/** Imports one served path; the page passes `import()`, a test a fake. */
export type VendorImport = (path: string) => Promise<unknown>;

export const VENDOR_FAILURE_TEXT =
  "The viewer for this file could not load. Reload the tab to try again.";

/**
 * A loader that imports each path once and shares the promise. A failed
 * import is forgotten, so the next open of the tab tries again.
 */
export function createVendorLoader(importer: VendorImport): (path: string) => Promise<VendorLoad> {
  const loads = new Map<string, Promise<VendorLoad>>();
  return (path) => {
    const known = loads.get(path);
    if (known) return known;
    const load = importer(path).then(
      (module): VendorLoad => ({ ok: true, module }),
      (err: unknown): VendorLoad => {
        loads.delete(path);
        devError(`[workbench] loading ${path} failed`, err);
        return { ok: false, text: VENDOR_FAILURE_TEXT };
      },
    );
    loads.set(path, load);
    return load;
  };
}

/** Load a vendored module by its path under `./vendor/`, once per page. */
export const loadVendor = createVendorLoader((path) => import(path));

const scriptLoads = new WeakMap<Document, Map<string, Promise<void>>>();

/** A window whose global AMD `define` (Monaco's loader) a script must not see. */
export type AmdWindow = Pick<Window, "fetch"> & { define?: unknown };

/**
 * How a classic script loads. `withoutAmdDefine`: the window it runs in with no
 * `define`. `ran`: true when the script set what it exports; false fails the load.
 */
export type ScriptLoadOptions = { withoutAmdDefine?: AmdWindow; ran?: () => boolean };

function appendScript(doc: Document, path: string): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    const script = doc.createElement("script");
    script.src = path;
    script.addEventListener("load", () => {
      resolve();
    });
    script.addEventListener("error", () => {
      reject(new Error(`could not load ${path}`));
    });
    doc.head.append(script);
  });
}

// A UMD bundle calls a global `define` when one exists, and Monaco's loader
// (loaded at start) throws on a second anonymous call. The script runs with
// `define` hidden, as when it ran before that loader. The cache is warmed
// first, so `define` is hidden only while the script revalidates and runs.
// The loader declares `var define`, so the property cannot be an accessor.
// A Monaco boot waits for it; a lazy Monaco language module loaded now is the risk.
async function appendWithoutAmdDefine(doc: Document, path: string, win: AmdWindow) {
  const warm = await win.fetch(path);
  if (!warm.ok) throw new Error(`could not fetch ${path}: status ${warm.status}`);
  await warm.blob();
  const define = win.define;
  win.define = undefined;
  try {
    await appendScript(doc, path);
  } finally {
    win.define = define;
  }
}

const quietLoads = new WeakMap<AmdWindow, Set<Promise<unknown>>>();

function trackQuiet(win: AmdWindow, load: Promise<void>): Promise<void> {
  const inFlight = quietLoads.get(win) ?? new Set<Promise<unknown>>();
  quietLoads.set(win, inFlight);
  // A failed load still ends the quiet time; its caller reads the error.
  const ended: Promise<unknown> = load
    .then(
      () => null,
      () => null,
    )
    .finally(() => {
      inFlight.delete(ended);
    });
  inFlight.add(ended);
  return load;
}

function loadsInFlight(win: AmdWindow): Promise<unknown>[] {
  return [...(quietLoads.get(win) ?? [])];
}

/** Resolves when no script is loading with `define` hidden in `win`; never rejects. */
export async function amdQuiet(win: AmdWindow): Promise<void> {
  for (let loads = loadsInFlight(win); loads.length > 0; loads = loadsInFlight(win)) {
    await Promise.all(loads);
  }
}

async function checkRan(added: Promise<void>, path: string, ran?: () => boolean) {
  await added;
  if (ran?.() === false) throw new Error(`${path} ran but set no global`);
}

/**
 * Add one classic `<script>` for `path` to `doc` and resolve when it has run.
 * A second call for the path shares the load; a failed load is forgotten.
 */
export function loadVendorScript(
  doc: Document,
  path: string,
  options: ScriptLoadOptions = {},
): Promise<void> {
  const loads = scriptLoads.get(doc) ?? new Map<string, Promise<void>>();
  scriptLoads.set(doc, loads);
  const known = loads.get(path);
  if (known) return known;
  const win = options.withoutAmdDefine;
  const added = win
    ? trackQuiet(win, appendWithoutAmdDefine(doc, path, win))
    : appendScript(doc, path);
  const shared = checkRan(added, path, options.ran).catch((err: unknown) => {
    loads.delete(path);
    devError(`[workbench] loading ${path} failed`, err);
    throw err;
  });
  loads.set(path, shared);
  return shared;
}
