/* ---------------------------------------------------------------------------
   The words of a container engine about an error, behind a button beside the
   short cause (ADR-0105 D17). `wbContainers`, `wbContainersDetail` and the shell
   window (`wb-console-ephemeral.ts`) draw them here.
   --------------------------------------------------------------------------- */

const MORE = "More detail";
const LESS = "Less detail";

/** The text that a box shows now. */
const drawn = new WeakMap<HTMLElement, string>();

/** Fill `box` with the button and `text`, or with nothing for "". A box that has this text
 * stays as it is, open or closed. */
export function drawMoreDetail(box: HTMLElement, text: string) {
  if ((drawn.get(box) ?? "") === text) return;
  drawn.set(box, text);
  if (text === "") {
    box.replaceChildren();
    return;
  }
  const button = document.createElement("button");
  button.type = "button";
  button.className = "btn";
  const said = document.createElement("pre");
  said.className = "more-detail-text";
  // The engine wrote it, so it is never markup.
  said.textContent = text;
  let open = false;
  const show = () => {
    said.hidden = !open;
    button.textContent = open ? LESS : MORE;
    button.setAttribute("aria-expanded", String(open));
  };
  button.addEventListener("click", () => {
    open = !open;
    show();
  });
  show();
  box.replaceChildren(button, said);
}
