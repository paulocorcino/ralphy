/* The `x-text` directive of every page, in place of Alpine's own. */

/** Shows `text` in `el`, and keeps the text node that is there. */
function setText(el: HTMLElement, text: string) {
  const node = el.firstChild;
  // nodeType 3 is a text node.
  if (node === null || node !== el.lastChild || node.nodeType !== 3) {
    el.textContent = text;
    return;
  }
  if (node.nodeValue !== text) node.nodeValue = text;
}

/** Alpine 3.17.5 makes a new text node at each run, for the same text too. In a size container,
 * WebKit then lays the page out with no text, and a list at its end scrolls to its top. */
export function textDirective(
  el: HTMLElement,
  { expression }: AlpineDirective,
  { evaluateLater, effect }: AlpineDirectiveUtilities,
) {
  const read = evaluateLater(expression);
  effect(() => {
    read((value: string | number | null | undefined) => {
      setText(el, String(value ?? ""));
    });
  });
}
