// The words of a client's checks in the drawer's Problems (ClientProblems.tsx). Pure: no React, no store.
import { formatCount } from "../../lib/format.ts";
import type { BrokenLink, CheckKind, LinkCheck, LinkTable } from "../../lib/links.ts";

export const CHECK_NAME: Record<CheckKind, string> = { rules: "The client's rules for its tables", links: "Links that lead nowhere", files: "Models and files that are not there" };
/** What each looks for, said until it has run. */
export const CHECK_WHAT: Record<CheckKind, string> = {
  rules: "A number two rows have, a row the game can never find, a list of the wrong length: in every table the game reads.",
  links: "Ids of items, skills, monsters, NPCs and quests that no row has, and wrong NPC numbers.",
  files: "Models, textures and icons the tables name and the client does not hold.",
};

/** The most lines of one table the drawer lists; the client's page lists all a check sends. */
export const DRAWER_LINES = 40;

/** The first lines of a table for the drawer, and what to say of the rest (`found`: all the table has); null when all
 *  are shown. */
export function firstLines(links: readonly BrokenLink[], found: number, limit = DRAWER_LINES): { shown: BrokenLink[]; rest: string | null } {
  const shown = links.slice(0, limit);
  return { shown, rest: found > shown.length ? `The first ${formatCount(shown.length)} of ${formatCount(found)} are listed here. Repair some and check again, or open the check on the client's page.` : null };
}

/** What a check found outside the table in front (`here`; null: nothing in it): "12 more in 3 other tables". Null when
 *  there is none. */
export function elsewhere(check: LinkCheck, here: LinkTable | null): string | null {
  const others = check.tables.filter((t) => t !== here);
  const lines = others.reduce((n, t) => n + t.found, 0);
  if (lines === 0) return null;
  const tables = `${formatCount(others.length)} ${here ? "other " : ""}${others.length === 1 ? "table" : "tables"}`;
  return `${formatCount(lines)} ${here ? "more " : ""}in ${tables}: ${others.slice(0, 4).map((t) => t.title.split(/[\\/]/).pop()).join(", ")}${others.length > 4 ? "…" : ""}`;
}
