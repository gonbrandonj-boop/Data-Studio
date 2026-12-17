/** The second click of a double click on a result or a card would act on what comes in its place: a double click changes a yes/no cell. */
export function dropSecondClick() {
  const types = ["mousedown", "mouseup", "click", "dblclick"];
  const drop = (e: Event) => {
    if ((e as MouseEvent).detail > 1) return e.preventDefault(), e.stopPropagation();
    for (const t of types) window.removeEventListener(t, drop, true);
  };
  for (const t of types) window.addEventListener(t, drop, true);
}
