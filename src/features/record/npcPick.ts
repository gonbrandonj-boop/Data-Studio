// An NPC's face picked by sight in its record editor (FacePicker.tsx), from the faces that exist (`legacy_npc_faces`). Pure.

import type { Field, Group } from "./form.ts";

/** Every face number once, in order, of those the game loads (0 to 65535). */
export const faceList = (numbers: number[]): number[] =>
  [...new Set(numbers.filter((n) => Number.isInteger(n) && n >= 0 && n <= 65535))].sort((a, b) => a - b);

const PORTRAIT = '[["model"]]';

/** The face picker's pick (RecordEditor.tsx `onPick`): the face's number goes into the form's Portrait model through the
 *  editor's own `write`, and what was typed in that field is forgotten, as after any pick. */
export const pickFace = (groups: Group[], write: (f: Field, text: string) => void, forget: (f: Field) => void) => (face: number): void => {
  const f = groups.flatMap((g) => g.fields).find((x) => JSON.stringify(x.at) === PORTRAIT);
  if (!f) return;
  write(f, String(face));
  forget(f);
};
