// The rules of the one box for a number that has names (NumberChoice.tsx): "0 - None". Pure: no React.

import type { Option } from "./form.ts";
import { searchModels } from "./modelPick.ts";

const labelOf = ([n, name]: Option): string => (name === String(n) ? name : `${n} - ${name}`);

/** A number with its name, "0 - None"; one without a name as it was typed. */
export function choiceLabel(options: readonly Option[], text: string): string {
  const option = options.find(([n]) => String(n) === text);
  return option ? labelOf(option) : text;
}

/** Signs a number is typed with: not a name that is looked for. */
const PLAIN = /^[\s\d+_-]*$/;

/** The choices whose number and name hold every word of `query`. A name looked for: that very name first, then those that
 *  start with it, then those that hold it as written; a number: that very number, then numbers holding it. */
export function searchChoices(options: readonly Option[], query: string): Option[] {
  const hits = searchModels(options.map(([model, name], row) => ({ model, row, name, uses: 0 })), query).map((c) => options[c.row as number] as Option);
  const words = query.trim().toLowerCase();
  if (PLAIN.test(words)) return hits;
  const rank = (o: Option) => {
    const name = o[1].toLowerCase();
    return name === words ? 0 : name.startsWith(words) ? 1 : labelOf(o).toLowerCase().includes(words) ? 2 : 3;
  };
  return hits.map((o) => [rank(o), o] as const).sort((a, b) => a[0] - b[0]).map(([, o]) => o);
}

/** What the box's text is: `number`, with the `text` of it for the form to keep exactly as typed (it says what is wrong with
 *  it), or words that look for a name. "15 s" is a name when the list has one, a wrong number when not; "36 - Linking
 *  hammer", and any other words after "36 -", is 36. `active`: the choice Enter takes, -1 for none. */
export function typedChoice(options: readonly Option[], typed: string): { text: string; number: boolean; hits: Option[]; active: number } {
  const named = /^\s*((?:[+-]?\d\w*)?)\s+-/.exec(typed);
  const text = named ? (named[1] as string) : typed;
  const hits = searchChoices(options, text);
  const number = named !== null || PLAIN.test(text) || (hits.length === 0 && /^\s*[+-]?\d/.test(text));
  return { text, number, hits, active: number ? hits.findIndex(([n]) => String(n) === text.trim()) : hits.length ? 0 : -1 };
}

/** The one choice words mean without a look at the list: the only one of that very name, or the only one found. */
export function sureChoice(options: readonly Option[], words: string): Option | undefined {
  const hits = searchChoices(options, words), name = words.trim().toLowerCase();
  const exact = hits.filter((o) => o[1].toLowerCase() === name);
  return exact.length === 1 ? exact[0] : hits.length === 1 ? hits[0] : undefined;
}

/** Where the list goes beside its box: under it, or above when there is more room there. Pixels of the window. */
export function listPlace(box: { left: number; top: number; bottom: number; width: number }, view: { width: number; height: number }): { left: number; top?: number; bottom?: number; minWidth: number; maxWidth: number; maxHeight: number } {
  const under = view.height - box.bottom - 12, over = box.top - 12, up = under < 200 && over > under;
  const maxWidth = Math.min(460, view.width - 16);
  // The widest list still ends inside the window.
  const left = Math.max(8, Math.min(box.left, view.width - 8 - Math.max(box.width, 280)));
  return { left, ...(up ? { bottom: view.height - box.top + 4 } : { top: box.bottom + 4 }), minWidth: box.width, maxWidth: Math.min(maxWidth, view.width - 8 - left), maxHeight: Math.min(288, up ? over : under) };
}
