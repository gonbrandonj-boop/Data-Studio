// A monster's values the client's file has no place for (EXP, gold, its drop places), typed in Quick edit for the old
// server's database and kept here until Review changes saves or drops them: by client, then by MobID. Nothing is sent
// from here. While some wait, the client's tab holds a mark, so closing it or the studio asks first.
import { create } from "zustand";
import type { Edit, MobEdits, Monster } from "../../lib/legacy/dbApi.ts";
import { editable, monsterEdits, type TypedDrop } from "../legacy/dbEdits.ts";

/** `monster`: what the database held when it was last read; `typed` and `drops`: what was typed over it. */
export interface ServerDraft {
  mob: number;
  name: string;
  monster: Monster;
  typed: Record<string, string>;
  drops: Record<number, TypedDrop>;
}
export type Drafts = Record<number, Record<number, ServerDraft>>;

export const useServerDrafts = create<{ drafts: Drafts }>(() => ({ drafts: {} }));

/** The changes a draft asks for: only what differs from what the database held. */
export const draftEdits = (d: ServerDraft): Edit[] => monsterEdits(d.monster, d.typed, d.drops);

const but = <T>(from: Record<number, T> | undefined, key: number): Record<number, T> => Object.fromEntries(Object.entries(from ?? {}).filter(([k]) => Number(k) !== key));

/** `drafts` with `d` kept, or dropped when nothing of it differs from the database. */
export function withDraft(drafts: Drafts, archiveId: number, d: ServerDraft): Drafts {
  const rest = but(drafts[archiveId], d.mob);
  const next = draftEdits(d).length ? { ...rest, [d.mob]: d } : rest;
  return Object.keys(next).length ? { ...but(drafts, archiveId), [archiveId]: next } : but(drafts, archiveId);
}

/** One name for an edit of a monster, for a review's ticks. */
export const editId = (mob: number, e: Edit): string => `${mob} ${e.kind === "value" ? e.column : `place ${e.place}`}`;

const placeText = (grade: string | null | undefined, rate: string | null | undefined): string => (grade == null ? "no row" : `grade ${grade}, rate ${rate ?? "0"}`);

/** One edit as a review lists it: what it changes, what the database held, what was typed. */
export function editWords(d: ServerDraft, e: Edit): { what: string; was: string; now: string } {
  if (e.kind === "value") return { what: e.column, was: d.monster.values[d.monster.columns.findIndex((c) => c.name === e.column)] ?? "", now: e.value };
  const held = d.monster.drops.find((p) => p.place === e.place);
  return { what: `Drop place ${e.place}`, was: placeText(held?.grade, held?.rate), now: e.kind === "clear" ? placeText("0", "0") : placeText(e.grade, e.rate) };
}

/** What a save sends of a client's drafts: each monster's edits but the ones in `off` (editId). */
export function extraOf(drafts: Record<number, ServerDraft> | undefined, off: ReadonlySet<string>): MobEdits[] {
  return Object.values(drafts ?? {}).flatMap((d) => {
    const edits = draftEdits(d).filter((e) => !off.has(editId(d.mob, e)));
    return edits.length ? [{ mob: d.mob, edits }] : [];
  });
}

/** `d` once `sent` is in the database: it holds those values now, and they are typed no more. */
export function afterSent(d: ServerDraft, sent: readonly Edit[]): ServerDraft {
  const [typed, drops] = [{ ...d.typed }, { ...d.drops }];
  const [values, places] = [[...d.monster.values], d.monster.drops.map((p) => ({ ...p }))];
  for (const e of sent) {
    if (e.kind === "value") {
      values[d.monster.columns.findIndex((c) => c.name === e.column)] = e.value;
      delete typed[e.column];
      continue;
    }
    const place = places.find((p) => p.place === e.place);
    if (place) [place.grade, place.rate] = e.kind === "clear" ? ["0", "0"] : [e.grade, e.rate];
    delete drops[e.place];
  }
  return { ...d, monster: { ...d.monster, values, drops: places }, typed, drops };
}

/** `d` over the monster as the database holds it now: what was typed stays. */
export const overNow = (d: ServerDraft, monster: Monster): ServerDraft => ({ ...d, monster });

/** The columns changed most, shown without a search. */
const FIRST = ["exp", "money1", "money2"];

/** The columns of Mobs offered in Quick edit: those the client's table has no column for (`paired` names the others).
 *  The ones changed most without a `query`; with one, every column it names. */
export function serverColumns(m: Monster, paired: readonly string[], query: string): { name: string; value: string }[] {
  const taken = new Set(paired.map((c) => c.toLowerCase()));
  const own = m.columns.flatMap((c, i) => (editable(c) && !taken.has(c.name.toLowerCase()) ? [{ name: c.name, value: m.values[i] ?? "" }] : []));
  const q = query.trim().toLowerCase();
  return q ? own.filter((c) => c.name.toLowerCase().includes(q)) : FIRST.flatMap((n) => own.filter((c) => c.name.toLowerCase() === n));
}

/** How many edits wait for a client, in words; null: none. */
export function waitingWords(drafts: Record<number, ServerDraft> | undefined): string | null {
  const n = Object.values(drafts ?? {}).reduce((sum, d) => sum + draftEdits(d).length, 0);
  return n ? `${n} value${n === 1 ? "" : "s"} typed for the server's database ${n === 1 ? "is" : "are"} not saved` : null;
}
