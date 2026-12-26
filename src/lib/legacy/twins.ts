// Open clients that share a name, told apart: each takes the folders above it that the others do not share
// (`Shaiya EP5 (backup)` beside `Shaiya EP5 (live)`), in every place its name is shown. A client alone under its name
// keeps the name as it is. Pure: no React, no store.

/** An open client as the names need it. */
export interface NamedClient {
  id: number;
  /** The name it has now: its folder's, or one given here before. */
  name: string;
  /** Its data.sah, data.spk or extracted folder. */
  path: string;
}

/** What a client was last given here: under which path, its own name, and the name shown. */
export interface KeptName {
  path: string;
  own: string;
  shown: string;
}

const folders = (path: string): string[] => path.split(/[\\/]/).filter(Boolean);

/** The folders above the client's own name, nearest first. A client's name is its folder's (`…\up\Shaiya EP5\data.sah`),
 *  and an extracted folder's is its last two (`…\up\Extracted at …\Data`): both leave the same ones above. */
const above = (path: string): string[] => folders(path).slice(0, -2).reverse();

/** For clients of one name: the fewest folders above each that tell them all apart, `null` when none does. */
function marks(paths: string[]): (string | null)[] {
  const chains = paths.map(above);
  const deepest = Math.max(...chains.map((c) => c.length));
  for (let depth = 1; depth <= deepest; depth++) {
    const labels = chains.map((c) => c.slice(0, depth).reverse().join("\\"));
    const distinct = new Set(labels.map((l) => l.toLowerCase())).size === labels.length;
    if (distinct && labels.every(Boolean)) return labels;
  }
  return paths.map(() => null);
}

/** The name each open client is shown under. One alone under its name: the name. Several: the name and what tells it
 *  apart; with nothing above them to tell (two drives' roots), its whole path. */
export function toldApart(clients: { id: number; own: string; path: string }[]): Map<number, string> {
  const groups = new Map<string, typeof clients>();
  for (const c of clients) groups.set(c.own.toLowerCase(), [...(groups.get(c.own.toLowerCase()) ?? []), c]);
  const out = new Map<number, string>();
  for (const group of groups.values()) {
    const [only] = group;
    if (only && group.length === 1) {
      out.set(only.id, only.own);
      continue;
    }
    const labels = marks(group.map((c) => c.path));
    group.forEach((c, i) => out.set(c.id, `${c.own} (${labels[i] ?? c.path})`));
  }
  return out;
}

/** The clients whose shown name must change, each with the name it has and the one it gets. `kept` remembers each
 *  client's own name between calls, so a name given here is never taken for the folder's: a client whose name is not
 *  the one given last (the studio's own part sent it anew) has its own name again. */
export function renames(clients: NamedClient[], kept: Map<number, KeptName>): Map<number, { was: string; now: string }> {
  const own = clients.map((c) => {
    const last = kept.get(c.id);
    return { id: c.id, path: c.path, own: last && last.path === c.path && last.shown === c.name ? last.own : c.name };
  });
  const shown = toldApart(own);
  const out = new Map<number, { was: string; now: string }>();
  for (const id of [...kept.keys()]) if (!clients.some((c) => c.id === id)) kept.delete(id);
  clients.forEach((c, i) => {
    const now = shown.get(c.id) ?? c.name;
    kept.set(c.id, { path: c.path, own: own[i]?.own ?? c.name, shown: now });
    if (now !== c.name) out.set(c.id, { was: c.name, now });
  });
  return out;
}

/** A tab's title under its client's new name: titles start with the client's name (`EP5 · Item.SData`), and an
 *  extracted folder's own tab is its name alone. */
export function retitled(title: string, was: string, now: string): string {
  if (title === was) return now;
  return title.startsWith(`${was} · `) ? `${now}${title.slice(was.length)}` : title;
}
