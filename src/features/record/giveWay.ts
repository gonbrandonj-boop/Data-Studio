// An open record form and a window that lies over it (What uses it). What that window opens elsewhere, a row, a file
// or a repair, would leave the form behind with what is typed in it. So a form with nothing to apply closes for it,
// and a form with values not applied stays: then nothing is opened, and a message says why. (leaveForms.ts says it.)

/** True: the form closed. False: it holds values not applied, and stays. */
type Form = () => boolean;

const open = new Set<Form>();

/** An open form says how it gives way. Returns what takes it off the list again. */
export function standsInTheWay(form: Form): () => void {
  open.add(form);
  return () => void open.delete(form);
}

export const STAYED = "Nothing was opened: apply or cancel the changes in the open form first";

/** Before a window over a form opens something elsewhere: true when no form is left in the way. `say` is told why
 *  when one is. */
export function formsGiveWay(say: (why: string) => void): boolean {
  const stayed = [...open].filter((form) => !form()).length;
  if (stayed) say(STAYED);
  return stayed === 0;
}
