// A monster's values the client's file has no place for (EXP, gold, its drop places), typed in Quick edit for the old
// server's database and kept here until Review changes saves or drops them: by client, then by MobID. Nothing is sent
// from here. While some wait, the client's tab holds a mark, so closing it or the studio asks first.
import { create } from "zustand";
import type { Edit, MobEdits, Monster } from "../../lib/legacy/dbApi.ts";
import { editable, monsterEdits, type TypedDrop } from "../legacy/dbEdits.ts";

/** `monster`: what the database held when it was last read; `typed` and `drops`: what was typed over it. `readAt`:
 *  when the database was read for `monster` (ms since 1970), so a draft a stopped studio left says how old it is. */
export interface ServerDraft {
  mob: number;
  name: string;
  monster: Monster;
  typed: Record<string, string>;
  drops: Record<number, TypedDrop>;
  readAt?: number;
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

/** `d` over the monster as the database holds it now (read at `at`): what was typed stays. */
export const overNow = (d: ServerDraft, monster: Monster, at?: number): ServerDraft => ({ ...d, monster, readAt: at ?? d.readAt });

// ---- kept on the disk for a studio that stops (serverKeep.ts) -----------------------------------------------------

/** The most monsters with typed values kept for one client, and the longest text of one value. */
export const KEPT_MOST = 2000, KEPT_TEXT = 4000;

const isText = (v: unknown, most = KEPT_TEXT): v is string => typeof v === "string" && v.length <= most;
const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const orNull = (v: unknown): v is string | null => v === null || isText(v);

function monsterFrom(v: unknown, mob: number): Monster | null {
  if (!isRecord(v) || v.mob !== mob || !Array.isArray(v.columns) || !Array.isArray(v.values) || !Array.isArray(v.drops)) return null;
  if (v.columns.length !== v.values.length || v.columns.length > 512 || v.drops.length > 64) return null;
  const columns = v.columns.every((c) => isRecord(c) && isText(c.name, 128) && isText(c.kind, 128) && typeof c.identity === "boolean");
  const drops = v.drops.every((p) => isRecord(p) && Number.isInteger(p.place) && orNull(p.grade) && orNull(p.rate));
  return columns && v.values.every(orNull) && drops ? (v as unknown as Monster) : null;
}

function draftFrom(v: unknown): ServerDraft | null {
  if (!isRecord(v) || !Number.isInteger(v.mob) || (v.mob as number) < 0 || !isText(v.name, 256) || !isRecord(v.typed) || !isRecord(v.drops)) return null;
  const monster = monsterFrom(v.monster, v.mob as number);
  if (!monster || !Object.values(v.typed).every((t) => isText(t))) return null;
  const drops: Record<number, TypedDrop> = {};
  for (const [place, d] of Object.entries(v.drops)) {
    if (!/^\d{1,3}$/.test(place)) return null;
    if (d === "clear") drops[Number(place)] = "clear";
    else if (isRecord(d) && isText(d.grade, 32) && isText(d.rate, 32)) drops[Number(place)] = { grade: d.grade, rate: d.rate };
    else return null;
  }
  const readAt = typeof v.readAt === "number" && Number.isFinite(v.readAt) && v.readAt > 0 ? v.readAt : undefined;
  return { mob: v.mob as number, name: v.name, monster, typed: v.typed as Record<string, string>, drops, readAt };
}

/** A client's drafts as a file of them holds them. The file is read as what it is, a file: a draft that is not shaped
 *  as one, or changes nothing, is left out and counted (`bad`), and never reaches a save. */
export function draftsFromKept(kept: unknown): { drafts: Record<number, ServerDraft>; bad: number } {
  const list = isRecord(kept) ? Object.values(kept) : [];
  const drafts: Record<number, ServerDraft> = {};
  let bad = 0;
  for (const v of list.slice(0, KEPT_MOST)) {
    const d = draftFrom(v);
    if (d && draftEdits(d).length > 0) drafts[d.mob] = d;
    else bad++;
  }
  return { drafts, bad: bad + Math.max(0, list.length - KEPT_MOST) };
}

/** What is said when a client opens and values typed for its server were left by a studio that stopped. */
export function keptWords(drafts: Record<number, ServerDraft>, bad: number, at: (ms: number) => string): string {
  const all = Object.values(drafts);
  const n = all.reduce((sum, d) => sum + draftEdits(d).length, 0);
  const read = all.flatMap((d) => (d.readAt ? [d.readAt] : []));
  const oldest = read.length ? ` The database was read for them ${read.length === all.length ? "" : "at the earliest "}${at(Math.min(...read))}: it may hold other values now, and Review changes reads it again.` : "";
  const left = bad ? ` ${bad} kept ${bad === 1 ? "entry was" : "entries were"} not readable and ${bad === 1 ? "was" : "were"} left out.` : "";
  return `${n} value${n === 1 ? "" : "s"} typed for the server's database ${n === 1 ? "was" : "were"} kept when the studio stopped and ${n === 1 ? "is" : "are"} back, not sent: Review changes of the monster table lists ${n === 1 ? "it" : "them"}.${oldest}${left}`;
}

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
