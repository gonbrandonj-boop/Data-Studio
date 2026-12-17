// What the grid draws beside an item's own value: six class flags, or a bar for its attack. Pure: the cell's text stays
// what is copied, searched, sorted and edited.

type CellLook = { kind: "classes"; on: boolean[] } | { kind: "bar"; share: number };

/** The attack of a full bar. */
const FULL = 2000;

export function cellLook(typeName: string, column: string, text: string): CellLook | null {
  if (typeName !== "Item") return null;
  if (column === "jobs" && /^\d+( \d+){5}$/.test(text)) return { kind: "classes", on: text.split(" ").map((n) => Number(n) !== 0) };
  if (column === "attack" && /^\d+$/.test(text)) return { kind: "bar", share: Math.min(1, Number(text) / FULL) };
  return null;
}

/** The letters a search marks: those of the class names it finds in the label, or all for a label like "All classes". */
export function foundLetters(on: boolean[], label: string, words: string[]): boolean[] {
  const found = (text: string) => words.some((w) => text.toLowerCase().includes(w.toLowerCase()));
  const names = label.split(", ");
  if (names.length !== on.filter(Boolean).length) return on.map(() => found(label));
  return on.map((is) => is && found(names.shift() ?? ""));
}

/** The default width of a column with a look; 0 for any other. A list of lapis has no classes in `jobs`, but a label. */
export function lookWidth(typeName: string, c: { key: string; title?: string }): number {
  if (typeName !== "Item") return 0;
  return c.key === "attack" ? 150 : c.key === "jobs" && c.title === "Classes" ? 184 : 0;
}
