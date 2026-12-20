// Find and replace across what a client's map places, and the repair of names the client has no file for. Finding is
// by the file a row names: part of it, the whole of it, or a pattern with * and ?. Replacing makes every found row
// name another file of its kind (library/replace.ts `replaceOps`: one edit a file, one undo step for all), and
// nothing else of a row changes. What would change is worked out first and shown, with whether the client has each
// new file: nothing is written before that is seen. A repair proposes files of the client whose name is near a
// missing one; which is right is the user's to say. Pure.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import type { WorldDoc } from "../../world/mapModel";
import { fileNames, leafOf } from "../library/browse.ts";
import { KINDS, type Kind } from "../library/library.ts";
import { replaceOps } from "../library/replace.ts";

/** The kinds whose rows name a file: every kind but the effects, whose rows name a sequence's number. */
export const FILE_KINDS: readonly Kind[] = KINDS.filter((k) => k.source !== "sequences");
/** The longest name a list holds: its slot is 256 bytes with the end mark. */
export const NAME_MOST = 255;

export type How = "part" | "whole" | "pattern";
export const HOW_WORDS: Record<How, string> = { part: "Part of the name", whole: "The whole name", pattern: "A pattern (* and ?)" };
export interface Query {
  text: string;
  how: How;
  /** A kind's id; "": every kind. */
  kind: string;
}
/** The rows of one kind that name one file (as the map spells it). */
export interface Found { kind: Kind; name: string; rows: number[] }

const plain = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** What `q` finds in a name: null when it does not, else what each * of a pattern stood for (none for the others).
 *  Null itself when nothing is typed. Letters match in either case, as the client's own lookup of a file does. */
export function matcherOf(q: Pick<Query, "text" | "how">): ((name: string) => string[] | null) | null {
  const text = q.text.trim();
  if (!text) return null;
  if (q.how === "part") {
    const want = text.toLowerCase();
    return (name) => (name.toLowerCase().includes(want) ? [] : null);
  }
  if (q.how === "whole") {
    const want = text.toLowerCase();
    return (name) => (name.toLowerCase() === want ? [] : null);
  }
  const re = new RegExp(`^${text.split(/([*?])/).map((p) => (p === "*" ? "(.*)" : p === "?" ? "." : plain(p))).join("")}$`, "is");
  return (name) => {
    const m = re.exec(name);
    return m ? m.slice(1) : null;
  };
}

/** The files `q` finds on the map, each with its rows (as the page numbers them): by kind, then the most rows first. */
export function find(doc: WorldDoc, q: Query): Found[] {
  const match = matcherOf(q), out: Found[] = [];
  if (!match) return out;
  for (const kind of FILE_KINDS) {
    if (q.kind && kind.id !== q.kind) continue;
    const by = new Map<string, Found>();
    fileNames(doc, kind).forEach((name, row) => {
      if (!name || !match(name)) return;
      const was = by.get(name.toLowerCase());
      if (was) was.rows.push(row);
      else by.set(name.toLowerCase(), { kind, name, rows: [row] });
    });
    out.push(...[...by.values()].sort((a, b) => b.rows.length - a.rows.length || a.name.localeCompare(b.name)));
  }
  return out;
}

/** What `name` becomes: each place the typed part stands replaced by `to`; `to` for a whole name; for a pattern, `to`
 *  with its first * standing for what the pattern's first * found, its second for the second, and so on (a * past the
 *  pattern's stands for nothing). Null when `q` does not find `name`. */
export function renamed(name: string, q: Pick<Query, "text" | "how">, to: string): string | null {
  const found = matcherOf(q)?.(name);
  if (!found) return null;
  if (q.how === "whole") return to;
  if (q.how === "part") return name.replace(new RegExp(plain(q.text.trim()), "gi"), () => to);
  let star = 0;
  return to.replace(/\*/g, () => found[star++] ?? "");
}

/** Why a list cannot hold `name`; null when it can. The save checks it again, and is the one that refuses. */
export function nameProblem(name: string): string | null {
  if (!name.trim()) return "it would name no file";
  if (name !== name.trim()) return "the name would begin or end with a space";
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(name)) return "the name would hold a control character";
  if (name.length > NAME_MOST) return `the name would be longer than ${NAME_MOST} characters`;
  return null;
}

/** One file's rows and what they would name. */
export interface Change { kind: Kind; from: string; to: string; rows: number[]; problem: string | null }

/** What replacing with `to` would change: a line a found file, without the files that would keep their name. */
export function changesOf(found: readonly Found[], q: Pick<Query, "text" | "how">, to: string): Change[] {
  const out: Change[] = [];
  for (const f of found) {
    const next = renamed(f.name, q, to);
    if (next === null || next.toLowerCase() === f.name.toLowerCase()) continue;
    out.push({ kind: f.kind, from: f.name, to: next, rows: f.rows, problem: nameProblem(next) });
  }
  return out;
}

/** The edits of `changes` (those with no problem): one step of the tab's edits. `rows`: how many rows they change. */
export function opsOf(doc: WorldDoc, changes: readonly Change[]): { ops: MapOp[]; rows: number } {
  const ops: MapOp[] = [];
  let rows = 0;
  for (const c of changes) {
    if (c.problem) continue;
    const made = replaceOps(doc, c.kind, c.rows, c.to);
    (ops.push(...made.ops), (rows += made.rows));
  }
  return { ops, rows };
}

/** The client's paths a name of `kind` may be at, in the order looked in (inspect.ts `filesNamed`). */
export function pathsFor(kind: Kind, name: string, audio: (name: string, music: boolean) => string[]): string[] {
  return kind.source === "audio" ? audio(name, kind.layer === "music") : [`${kind.folder}\\${name.replace(/\//g, "\\")}`];
}

// ---- repair ---------------------------------------------------------------------------------------------------------

const stemOf = (name: string) => leafOf(name).replace(/\.[^.]*$/, "").toLowerCase();
const endOf = (name: string) => (/\.([^.\\/]*)$/.exec(name)?.[1] ?? "").toLowerCase();

/** How many letters must be put in, taken out or changed to make `a` into `b`; `most + 1` once it is past `most`. */
export function lettersApart(a: string, b: string, most: number): number {
  if (Math.abs(a.length - b.length) > most) return most + 1;
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    let least = i;
    for (let j = 1; j <= b.length; j++) {
      const v = Math.min(row[j]! + 1, next[j - 1]! + 1, row[j - 1]! + (a[i - 1] === b[j - 1] ? 0 : 1));
      (next.push(v), (least = Math.min(least, v)));
    }
    if (least > most) return most + 1;
    row = next;
  }
  return row[b.length]!;
}

export interface Proposal { name: string; why: string }

/** The files of `files` (a kind's, named below its folder) whose name is near the missing `name`, the nearest first:
 *  the same file in another folder, the same name with another ending, the same name with another number at its end,
 *  then names a letter or two apart. None when nothing is near: no file is proposed for the sake of proposing one. */
export function proposals(name: string, files: readonly string[], most = 5): Proposal[] {
  const stem = stemOf(name), end = endOf(name), leaf = leafOf(name).toLowerCase(), base = stem.replace(/\d+$/, "");
  const far = Math.max(1, Math.min(2, Math.floor(stem.length / 4)));
  const out: (Proposal & { rank: number; apart: number })[] = [];
  for (const file of files) {
    if (file.toLowerCase() === name.toLowerCase()) continue;
    const s = stemOf(file), e = endOf(file);
    if (leafOf(file).toLowerCase() === leaf) out.push({ name: file, why: "the same file name, in another folder", rank: 0, apart: 0 });
    else if (s === stem) out.push({ name: file, why: `the same name, ending in .${e || "nothing"} and not .${end || "nothing"}`, rank: 1, apart: 0 });
    else if (stem.length >= 3 && base.length >= 2 && base !== stem && s.replace(/\d+$/, "") === base && s !== base) out.push({ name: file, why: "the same name with another number", rank: 2, apart: Math.abs(Number(/\d+$/.exec(s)?.[0] ?? 0) - Number(/\d+$/.exec(stem)?.[0] ?? 0)) });
    else if (stem.length >= 4) {
      const apart = lettersApart(stem, s, far);
      if (apart <= far) out.push({ name: file, why: apart === 1 ? "one letter apart" : `${apart} letters apart`, rank: 3, apart });
    }
  }
  out.sort((a, b) => a.rank - b.rank || a.apart - b.apart || Number(endOf(b.name) === end) - Number(endOf(a.name) === end) || a.name.localeCompare(b.name));
  return out.slice(0, most).map(({ name: n, why }) => ({ name: n, why }));
}

/** A missing file of the map: its rows, and what the client has that it may have meant. */
export interface Repair { kind: Kind; name: string; rows: number[]; proposals: Proposal[] }

/** The repairs of a map: for each file of `missing` (a kind's id and the name in lower case, joined by "|") its rows
 *  and the proposals from that kind's files. The most rows first. */
export function repairsOf(doc: WorldDoc, missing: ReadonlySet<string>, files: ReadonlyMap<string, readonly string[]>): Repair[] {
  const out: Repair[] = [];
  for (const kind of FILE_KINDS) {
    const by = new Map<string, Repair>();
    fileNames(doc, kind).forEach((name, row) => {
      if (!name || !missing.has(`${kind.id}|${name.toLowerCase()}`)) return;
      const was = by.get(name.toLowerCase());
      if (was) was.rows.push(row);
      else by.set(name.toLowerCase(), { kind, name, rows: [row], proposals: proposals(name, files.get(kind.id) ?? []) });
    });
    out.push(...by.values());
  }
  return out.sort((a, b) => b.rows.length - a.rows.length || a.name.localeCompare(b.name));
}
