// The effect browser's rules: which of a client's files are effects, effect meshes and effect sets, how they are
// searched, and which rows of a long list are on screen. Pure: no React, no Tauri.

export type EffectKind = "effect" | "mesh" | "set";

/** One effect file of a client. */
export interface EffectFile {
  entry: number;
  name: string;
  /** Its folder in the client, from the top. */
  folder: string;
  kind: EffectKind;
  size: number;
  formatId: string;
  /** Why the game does not read it by its name, when it does not. */
  mark: string | null;
}

export const EFFECT_KINDS: readonly { id: EffectKind; label: string; hint: string }[] = [
  { id: "effect", label: "Effects", hint: ".EFT: emitters and the sequences maps, skills and items play" },
  { id: "mesh", label: "Meshes", hint: ".3DE: the moving meshes emitters draw or follow" },
  { id: "set", label: "Sets", hint: ".Seff: the effects a weapon's enchant steps show" },
];

const BY_FORMAT: Record<string, EffectKind> = { "legacy-eft": "effect", "legacy-3de": "mesh", "legacy-seff": "set" };
/** The kind of effect file the format `formatId` is; null for any other file. */
export const kindOf = (formatId: string): EffectKind | null => BY_FORMAT[formatId] ?? null;

/** `files` by folder and name, as the client's tree orders them. */
export const sorted = (files: readonly EffectFile[]): EffectFile[] =>
  [...files].sort((a, b) => a.folder.localeCompare(b.folder, "en", { sensitivity: "base" }) || a.name.localeCompare(b.name, "en", { sensitivity: "base", numeric: true }));

/** The files of `kind` (null: every kind) whose folder and name hold every word of `query`, any case. */
export function found(files: readonly EffectFile[], query: string, kind: EffectKind | null): EffectFile[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return files.filter((f) => {
    if (kind !== null && f.kind !== kind) return false;
    const text = `${f.folder}\\${f.name}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

/** How many of `files` are of each kind. */
export const countsOf = (files: readonly EffectFile[]): Record<EffectKind, number> =>
  files.reduce((n, f) => ((n[f.kind] += 1), n), { effect: 0, mesh: 0, set: 0 } as Record<EffectKind, number>);

/** The rows of a list of `count` rows, each `row` high, that a box `height` high scrolled to `top` shows, with `over`
 *  more to each side: from `first` up to, not with, `end`. */
export function windowOf(top: number, height: number, row: number, count: number, over = 6): { first: number; end: number } {
  if (count <= 0 || row <= 0) return { first: 0, end: 0 };
  const first = Math.max(0, Math.min(count - 1, Math.floor(Math.max(0, top) / row) - over));
  const end = Math.min(count, Math.ceil((Math.max(0, top) + Math.max(0, height)) / row) + over);
  return { first, end: Math.max(end, first) };
}
