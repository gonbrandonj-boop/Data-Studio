// What was typed into Find, with its qualifiers taken out: `in:` a client, `lang:` a language, `is:` how what is
// shown stands, `kind:` what is looked for, `id:` a number alone, and quotes for a name as it is written. Pure:
// findRules.ts reads the scope words, findMore.ts asks the studio.
import { asked, type Scope } from "./findRules.ts";

/** How what a hit shows stands: an open table's unsaved edits, the change list's copy, or the client's saved file. */
export type Fresh = "unsaved" | "listed" | "saved";

export interface Ask {
  scope: Scope;
  text: string;
  /** Only the number, or the whole name: nothing near it. */
  exact: boolean;
  /** `in:` words: only the clients whose name or path holds one of them. */
  clients: string[];
  /** `lang:`: only texts of this language. */
  language: string | null;
  /** `is:`: only what stands so. */
  fresh: Fresh | null;
  /** Qualifiers that say nothing here, as they were typed: said, never passed over. */
  unknown: string[];
}

const QUALIFIER = /(^|\s)(in|lang|is|kind|id):(?:"([^"]*)"|(\S*))/gi;
const FRESH: Record<string, Fresh> = { unsaved: "unsaved", edited: "unsaved", listed: "listed", staged: "listed", saved: "saved" };

/** The word that asks for each scope, as the chips write it; "any" has none. */
export const SCOPE_WORD: Record<Scope, string> = { any: "", command: ">", file: "file", text: "text", task: "task", item: "item", monster: "mob", npc: "npc", quest: "quest", playerSkill: "skill", npcSkill: "mobskill", set: "set" };

/** The scopes Find's chips offer, in their order, each with what the chip says. */
export const SCOPE_CHIPS: readonly (readonly [Scope, string])[] = [
  ["any", "All"], ["item", "Items"], ["monster", "Monsters"], ["npc", "NPCs"], ["quest", "Quests"], ["playerSkill", "Skills"], ["set", "Sets"],
  ["text", "Texts"], ["file", "Files"], ["command", "Commands"], ["task", "Tasks"],
];

export function askedFor(q: string): Ask {
  const out: Ask = { scope: "any", text: "", exact: false, clients: [], language: null, fresh: null, unknown: [] };
  let kind: Scope | null = null;
  let id: string | null = null;
  const rest = q.replace(QUALIFIER, (whole: string, _lead: string, name: string, quoted: string | undefined, bare: string | undefined) => {
    const value = (quoted ?? bare ?? "").trim();
    const key = name.toLowerCase();
    if (!value) out.unknown.push(whole.trim());
    else if (key === "in") out.clients.push(value.toLowerCase());
    else if (key === "lang") out.language = value.toUpperCase();
    else if (key === "id") id = value;
    else if (key === "is") {
      const fresh = FRESH[value.toLowerCase()];
      if (fresh) out.fresh = fresh;
      else out.unknown.push(whole.trim());
    } else {
      const scope = asked(`${value} x`).scope;
      if (scope === "any") out.unknown.push(whole.trim());
      else kind = scope;
    }
    return " ";
  });
  const typed = asked(rest);
  const quoted = /^"(.+)"$/.exec(typed.text);
  out.scope = typed.scope === "any" && kind ? kind : typed.scope;
  out.text = id ?? (quoted ? quoted[1]!.trim() : typed.text);
  out.exact = id !== null || quoted !== null;
  return out;
}

/** What is typed, without the words that say what is looked for: the name, the qualifiers kept. */
function bare(q: string): string {
  const typed = q.trim().replace(/(^|\s)kind:\S*/gi, " ").trim();
  if (typed.startsWith(">")) return typed.slice(1).trim();
  const [, first, rest] = /^(\S+)\s+(.*)$/.exec(typed) ?? [];
  return first !== undefined && rest && asked(`${first} x`).scope !== "any" ? rest : typed;
}

/** `q` asking for `scope` instead of what it asked for: what a chip writes into the box. */
export function withScope(q: string, scope: Scope): string {
  const rest = bare(q);
  const word = SCOPE_WORD[scope];
  return word ? `${word} ${rest}` : rest;
}

/** `q` asking in the client called `name` alone, or in every client again with `null`. */
export function withClient(q: string, name: string | null): string {
  const rest = q.replace(/(^|\s)in:(?:"[^"]*"|\S*)/gi, " ").replace(/\s+/g, " ").trim();
  if (name === null) return rest;
  const word = /\s/.test(name) ? `in:"${name.replaceAll('"', "")}"` : `in:${name}`;
  return `${rest} ${word}`.trim();
}

/** The clients an ask is of: all of them, or those whose name or path holds one of its `in:` words. */
export function clientsAsked<C extends { name: string; path: string }>(ask: Pick<Ask, "clients">, all: readonly C[]): C[] {
  if (!ask.clients.length) return [...all];
  return all.filter((c) => ask.clients.some((word) => c.name.toLowerCase().includes(word) || c.path.toLowerCase().includes(word)));
}

/** A step along a list of `count` rows from `at`, for the keys that move the choice: it stops at the ends. */
export function stepTo(at: number, count: number, key: "ArrowDown" | "ArrowUp" | "PageDown" | "PageUp" | "Home" | "End", page = 8): number {
  if (count <= 0) return -1;
  const to = key === "Home" ? 0 : key === "End" ? count - 1 : at + (key === "ArrowDown" ? 1 : key === "ArrowUp" ? -1 : key === "PageDown" ? page : -page);
  return Math.max(0, Math.min(count - 1, to));
}
