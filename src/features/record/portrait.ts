// An NPC's portrait in the record editor: the picture its Portrait model names, which its windows show
// (`interface\NpcFace\<model>.tga`). Pure.

/** The Portrait model asked for, or why there is none to ask for. */
type Want = { model: number } | { why: string };
/** What came back for a number: its picture, or why there is none. */
export type Got = { model: number; url: string } | { model: number; why: string };
export type View = { url: string } | { text: string; status?: true };

/** What the field holds: typed text that cannot be written (the draft keeps the last good value then), else the draft's
 *  value, which typed text that can be written reads as (`0x26` is 38). `typed`: the editor's entry for the field. */
export const portraitText = (typed: { text: string; why: string | null } | undefined, drafted: string | undefined): string | undefined =>
  typed?.why ? typed.text : drafted;

/** The picture to ask for: the Portrait model as the field holds it now. */
export const portraitOf = (text: string | undefined): Want =>
  text !== undefined && /^-?\d+$/.test(text) ? { model: Number(text) } : { why: "The Portrait model is not a number, so the windows show no portrait" };

/** What the portrait shows: the picture or the words that came back for the number asked for, never another number's. */
export function portraitView(want: Want, got: Got | null): View {
  if ("why" in want) return { text: want.why, status: true };
  if (got?.model !== want.model) return { text: "Loading the portrait…" };
  return "url" in got ? { url: got.url } : { text: got.why, status: true };
}
