import { devWarn } from "./wb-log.ts";

const pascal = (name: string) =>
  name.replaceAll(
    /(\w)(\w*)(_|-|\s*)/gu,
    (_: string, first: string, rest: string) => first.toUpperCase() + rest.toLowerCase(),
  );

// Lucide's default `<svg>` attributes, at the stroke width the page draws.
const LUCIDE_ATTRS = {
  xmlns: "http://www.w3.org/2000/svg",
  width: 24,
  height: 24,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  "stroke-width": 1.75,
  "stroke-linecap": "round",
  "stroke-linejoin": "round",
};

// Ralphy's own icons, drawn in lucide's style, for a name no lucide icon reads
// well at the page's size (docs/design-system/icon.md). One here wins over
// lucide's icon of the same name.
export const OWN_ICONS: Partial<Record<string, LucideIcon>> = {
  gpu: [
    "svg",
    LUCIDE_ATTRS,
    [
      ["path", { d: "M3 4v16" }],
      ["path", { d: "M3 6h16a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H3" }],
      ["path", { d: "M7 17v3h7v-3" }],
      ["circle", { cx: 8.5, cy: 11.5, r: 2 }],
      ["circle", { cx: 15.5, cy: 11.5, r: 2 }],
    ],
  ],
  vault: [
    "svg",
    LUCIDE_ATTRS,
    [
      ["rect", { x: 3, y: 4, width: 18, height: 16, rx: 2.5 }],
      ["circle", { cx: 10, cy: 12, r: 4.5 }],
      ["path", { d: "M10 7.5v1" }],
      ["path", { d: "M10 15.5v1" }],
      ["path", { d: "M5.5 12h1" }],
      ["path", { d: "M13.5 12h1" }],
      ["circle", { cx: 10, cy: 12, r: 0.5 }],
      ["path", { d: "M17.5 9v6" }],
    ],
  ],
};

const iconNamed = (name: string): LucideIcon | undefined =>
  // oxlint-disable-next-line typescript/no-unnecessary-condition -- a page may lack lucide
  OWN_ICONS[name] ?? window.lucide?.icons[pascal(name)];

// `x-icon="'name'"` draws an icon, Ralphy's own or lucide's, INTO its own
// `<svg>`. It never swaps the element (lucide's `createIcons` replaces it), so
// it is still the node Alpine bound: the icon renders wherever Alpine
// initializes an element — page load, a new `x-if` branch, a new `x-for` row —
// and a changed name redraws it. The output matches `createIcons` (lucide
// 0.460.0): the icon's default attributes where the markup set none,
// `data-lucide` (the stylesheets select on it), and the `lucide lucide-<name>`
// classes.
export function iconDirective(
  el: HTMLElement,
  { expression }: AlpineDirective,
  { evaluateLater, effect }: AlpineDirectiveUtilities,
) {
  const read = evaluateLater(expression);
  const authored = new Set(el.getAttributeNames());
  let drawn: string | null = null;
  effect(() => {
    read((name) => {
      if (name === drawn) return;
      if (drawn !== null && drawn !== "") el.classList.remove(`lucide-${drawn}`);
      drawn = name;
      const node = iconNamed(name);
      if (!node) {
        devWarn(`x-icon: no icon named "${name}"`);
        el.replaceChildren();
        return;
      }
      const [, attrs, children] = node;
      for (const [key, value] of Object.entries(attrs)) {
        // `class` is merged below: `:class` on the same element owns the rest.
        if (key !== "class" && !authored.has(key)) el.setAttribute(key, String(value));
      }
      el.dataset["lucide"] = name;
      el.classList.add("lucide", `lucide-${name}`);
      el.replaceChildren(...children.map((child) => window.lucide.createElement(child)));
    });
  });
}
