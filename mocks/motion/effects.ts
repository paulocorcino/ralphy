const root = document.documentElement;
const active = new Set<Animation>();
const currentMode = () => root.dataset.motion;
export const factor = () => (currentMode() === "slow" ? 4 : currentMode() === "normal" ? 1 : 0);
export const one = (selector: string) => document.querySelector<HTMLElement>(selector);
export const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];

export function setMode(mode: string) {
  for (const animation of active) animation.cancel();
  root.dataset.motion = mode;
}

function animate(el: HTMLElement, frames: Keyframe[], time: number, cleanup?: () => void) {
  if (!factor()) {
    cleanup?.();
    return;
  }
  const animation = el.animate(frames, {
    duration: time * factor(),
    easing: getComputedStyle(root).getPropertyValue("--settle").trim(),
  });
  active.add(animation);
  const end = () => {
    active.delete(animation);
    cleanup?.();
  };
  animation.finished.then(end, end);
}

function reveal(el: HTMLElement, offset = 4) {
  animate(
    el,
    [
      { opacity: 0, translate: "0 " + offset + "px" },
      { opacity: 1, translate: "0 0" },
    ],
    160,
  );
}

function observe(target: string, options: MutationObserverInit, callback: MutationCallback) {
  const el = one(target);
  if (el) new MutationObserver(callback).observe(el, options);
}

// The marker moves between tab edges. It follows the real widths even after a tab is closed.
function tabs() {
  let last = one(".tab.active");
  observe(
    ".tabstrip",
    {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["class"],
    },
    () => {
      const current = one(".tab.active");
      if (!current || last === current) return;
      const from = last?.getBoundingClientRect();
      last = current;
      const to = current.getBoundingClientRect();
      if (!from?.width || !to.width) return;
      current.style.setProperty("--tab-x", from.left - to.left + "px");
      current.style.setProperty("--tab-ratio", String(from.width / to.width));
    },
  );
}

// The tree recycles rows on scroll. Only reveal the children of a folder opened by a click.
function folder(target: HTMLElement) {
  const row = target.closest(".wb-row.wb-lazy:not(.wb-expanded)");
  const tree = row?.parentElement;
  if (!tree || !row) return;
  const title = row.textContent;
  const seen = new Set([...tree.children].map((child) => child.textContent));
  const afterLoad = new MutationObserver(() => {
    if (tree.querySelector(".wb-loading")) return;
    const children = [...tree.querySelectorAll<HTMLElement>(".wb-row")];
    if (!children.some((child) => child.textContent === title && child.matches(".wb-expanded")))
      return;
    if (children.length <= seen.size) return;
    afterLoad.disconnect();
    for (const child of children) {
      if (!seen.has(child.textContent)) reveal(child, -3);
    }
  });
  afterLoad.observe(tree, { childList: true, subtree: true, attributeFilter: ["class"] });
  window.setTimeout(() => afterLoad.disconnect(), 500);
}

function layer(el: HTMLElement) {
  el.setAttribute("x-ignore", "");
  el.inert = true;
  el.setAttribute("aria-hidden", "true");
  el.style.pointerEvents = "none";
  document.body.append(el);
}

// Fit the terminal once. Reveal the extra area without ever stretching a glyph.
function resize(win: HTMLElement) {
  const from = win.getBoundingClientRect();
  const wasMax = win.matches(".maximized");
  requestAnimationFrame(() => {
    if (!win.isConnected || win.matches(".maximized") === wasMax) return;
    const to = win.getBoundingClientRect();
    const top = Math.max(0, from.top - to.top);
    const right = Math.max(0, to.right - from.right);
    const bottom = Math.max(0, to.bottom - from.bottom);
    const left = Math.max(0, from.left - to.left);
    if (!wasMax) {
      const clipPath = `inset(${top}px ${right}px ${bottom}px ${left}px)`;
      animate(win, [{ clipPath }, { clipPath: "inset(0)" }], 220);
      return;
    }
    const outline = document.createElement("div");
    outline.className = "motion-outline";
    layer(outline);
    const box = (r: DOMRect, opacity: number) => ({
      left: r.left + "px",
      top: r.top + "px",
      width: r.width + "px",
      height: r.height + "px",
      opacity,
    });
    animate(outline, [box(from, 0.75), box(to, 0)], 220, () => outline.remove());
  });
}

function interaction(e: MouseEvent) {
  if (!factor() || !(e.target instanceof HTMLElement || e.target instanceof SVGElement)) return;
  const target = e.target.closest<HTMLElement>(".session-max, .session-titlebar, .wb-row");
  if (!target) return;
  if (target.matches(".wb-row")) return folder(target);
  const win = target.closest<HTMLElement>(".session-window");
  if (win) resize(win);
}

function trail() {
  const selector = ".trail-node:is(.st-planning,.st-executing)";
  let last: HTMLElement | null = null;
  let previousSteps: string | null = null;
  observe(
    ".runs",
    { subtree: true, attributes: true, attributeFilter: ["class"], childList: true },
    () => {
      const next = one(selector);
      if (!next?.offsetWidth) {
        last = null;
        return;
      }
      const plan = one(".plan-steps");
      if (plan && plan.textContent !== previousSteps) {
        if (previousSteps !== null && plan.textContent?.trim()) reveal(plan);
        previousSteps = plan.textContent ?? "";
      }
      const prev = last;
      last = next;
      if (!factor() || !prev?.isConnected || prev === next) return;
      const a = prev.getBoundingClientRect();
      const b = next.getBoundingClientRect();
      if (Math.abs(a.top - b.top) > 2) return;
      const line = document.createElement("div");
      line.className = "motion-stroke";
      line.style.left = a.left + "px";
      line.style.top = a.bottom + 2 + "px";
      layer(line);
      animate(
        line,
        [
          { width: a.width + "px", translate: "0 0", opacity: 0.6 },
          { width: b.width + "px", translate: b.left - a.left + "px 0", opacity: 1, offset: 0.76 },
          { width: b.width + "px", translate: b.left - a.left + "px 0", opacity: 0 },
        ],
        280,
        () => line.remove(),
      );
    },
  );
}

function cards() {
  return all(".kanban-cols .kanban-card").map((card) => ({
    card,
    id: card.querySelector(".kc-num")?.textContent,
    column: card.closest(".kanban-col"),
    box: card.getBoundingClientRect(),
  }));
}

// A moving card would be clipped by both scroll containers. Its temporary copy is inert.
function moveCard(card: HTMLElement, from: DOMRect, to: DOMRect) {
  if (to.right > innerWidth || from.left < 0) {
    reveal(card);
    return;
  }
  const copy = card.cloneNode(true);
  if (!(copy instanceof HTMLElement)) return;
  const x = from.left - to.left;
  const y = from.top - to.top;
  copy.classList.add("motion-card");
  copy.style.cssText = `left:${to.left}px; top:${to.top}px; width:${to.width}px`;
  layer(copy);
  animate(card, [{ opacity: 0 }, { opacity: 0 }], 280);
  animate(copy, [{ translate: `${x}px ${y}px` }, { translate: "0 0" }], 280, () => copy.remove());
}

function board() {
  let before = cards();
  observe(".kanban-cols", { childList: true, subtree: true }, () => {
    const after = cards();
    const moved = after.find((row) =>
      before.some((old) => old.id === row.id && old.column !== row.column),
    );
    if (factor() && moved && before.length === after.length) {
      for (const row of after) {
        const from = before.find((item) => item.id === row.id)?.box;
        if (!from?.width || !row.box.width) continue;
        if (moved === row) moveCard(row.card, from, row.box);
        else if (from.top !== row.box.top) {
          const translate = "0 " + (from.top - row.box.top) + "px";
          animate(row.card, [{ translate }, { translate: "0 0" }], 220);
        }
      }
    }
    before = after;
  });
}

function toasts() {
  observe("body", { childList: true }, (records) => {
    for (const record of records) {
      for (const item of record.removedNodes) {
        if (!(item instanceof HTMLElement) || !item.matches(".wb-toast") || item.inert) continue;
        if (!factor() || one(".wb-toast")) continue;
        layer(item);
        animate(item, [{ opacity: 1 }, { opacity: 0, translate: "0 4px" }], 120, () =>
          item.remove(),
        );
      }
    }
  });
}

export function effects() {
  tabs();
  trail();
  board();
  toasts();
  document.addEventListener("click", interaction, true);
  document.addEventListener("dblclick", interaction, true);
}
