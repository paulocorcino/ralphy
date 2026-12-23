/* ---------------------------------------------------------------------------
   The place of a floating menu: under its button when it fits, and moved the
   least that keeps it whole inside the page. The menu is `position: fixed`,
   so no panel clips it.
   --------------------------------------------------------------------------- */

/** The gap between a menu and its button, and the least one to the page's edge. */
const GAP = 4;
const EDGE = 8;

type Box = { width: number; height: number };

/** Where `size` starts: at `start`, or moved back to end inside `limit`; never before the edge. */
export function insidePage(start: number, size: number, limit: number) {
  return Math.max(EDGE, Math.min(start, limit - size - EDGE));
}

/** Where a menu of size `menu` goes: its left edge on the button's. */
export function floatPlace(anchor: { left: number; bottom: number }, menu: Box, page: Box) {
  return {
    left: insidePage(anchor.left, menu.width, page.width),
    top: insidePage(anchor.bottom + GAP, menu.height, page.height),
  };
}

/** Keep `menu` placed at `anchor` while it opens, grows, or the page changes size. */
export function followAnchor(
  anchor: HTMLElement | undefined,
  menu: HTMLElement | undefined,
  window: Window,
) {
  if (!anchor || !menu || typeof ResizeObserver !== "function") return;
  const place = () => {
    if (menu.offsetWidth === 0) return;
    const size = { width: menu.offsetWidth, height: menu.offsetHeight };
    const page = { width: window.innerWidth, height: window.innerHeight };
    const at = floatPlace(anchor.getBoundingClientRect(), size, page);
    menu.style.left = `${at.left}px`;
    menu.style.top = `${at.top}px`;
  };
  new ResizeObserver(place).observe(menu);
  window.addEventListener("resize", place);
}
