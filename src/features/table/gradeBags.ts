// The words and the order of Drop grades (Grades.tsx), and of the user's own names for them. Pure: no React, no Tauri.
import type { IconCell } from "../../lib/api";

export interface BagItem {
  /** The item's ID: type x 1000 + type id. */
  key: string;
  name: string;
  icon: IconCell | null;
}
/** commands/grades.rs `ItemGrades`. */
export interface ItemGrades {
  bags: { grade: number; items: BagItem[] }[];
  /** The smallest grade nothing uses. */
  free: number;
}
interface Bag {
  grade: number;
  items: BagItem[];
}

/** Every bag by its number: those that hold items, and the one that is open. */
export function bagsOf(grades: ItemGrades, open: number | null): Bag[] {
  const held = new Map(grades.bags.map((b) => [b.grade, b.items]));
  const all = new Set([...held.keys(), ...(open === null ? [] : [open])]);
  return [...all].sort((a, b) => a - b).map((grade) => ({ grade, items: held.get(grade) ?? [] }));
}

/** The grade of each item that has one, by its ID: from the table itself, whatever columns the grid shows. */
export const heldBy = (grades: { bags: { grade: number; items: { key: string }[] }[] } | null): ReadonlyMap<string, number> => new Map(grades?.bags.flatMap((b) => b.items.map((i) => [i.key, b.grade] as const)));

export const countWords = (n: number): string => (n === 0 ? "empty" : `${n} item${n === 1 ? "" : "s"}`);

/** A row key of the item table, `(type << 8) | id`, as the item's ID. */
export const itemId = (key: number): string => String((key >> 8) * 1000 + (key & 255));

/** The grade typed, or null. 0 is no grade, and an item keeps its grade in two bytes. */
export function gradeTyped(text: string): number | null {
  const n = Number(text.trim());
  return /^\d+$/.test(text.trim()) && n >= 1 && n <= 0xffff ? n : null;
}

export interface GradeMark {
  name: string;
  /** #rrggbb, or "". */
  color: string;
  note: string;
  tier: string;
}
export interface GradeNames {
  grades: Record<string, GradeMark>;
  readOnly: string | null;
}
export const NO_MARK: GradeMark = { name: "", color: "", note: "", tier: "" };

/** What of `typed` is not what is `saved`. */
export const changedOf = (saved: GradeMark, typed: Partial<GradeMark>): Partial<GradeMark> =>
  Object.fromEntries(Object.entries(typed).filter(([field, value]) => value.trim() !== saved[field as keyof GradeMark]));

/** The mark of a grade as a window shows or the user types it: `007` is 7. */
export const markOf = (names: GradeNames, grade: number | string): GradeMark => names.grades[String(Number(grade))] ?? NO_MARK;

/** `Boss, tier S`; of a grade with a color alone, the color. */
export const markWords = ({ name, tier, color }: GradeMark): string => [name, tier && `tier ${tier}`].filter(Boolean).join(", ") || (color && `color ${color}`);
