// What Home shows, worked out from what the studio knows (Direction D v31, the Home page; docs/REDESIGN.md, D1):
// the thing to go on with, what was opened lately, and the tools with the reason one is off. Nothing here is made
// up: a list with nothing in it says so, and a tool that needs a client says which.

export interface RecentPlaceLike {
  id: string;
  kind: "client" | "folder";
  path: string;
  name: string;
  openedMs: number;
  gone: string | null;
  kept?: string | null;
}
export interface RecentProjectLike {
  name: string;
  dir: string;
  openedMs: number;
}

/** One line of "Recent": a client's archive, an extracted folder, or a project. */
export interface RecentRow {
  key: string;
  kind: "client" | "folder" | "project";
  name: string;
  /** Its data.sah, its folder, or the project's folder. */
  path: string;
  openedMs: number;
  /** Why it cannot be opened any more, in the studio's words; null while it can. */
  gone: string | null;
  /** A client kept as a project: the project's folder. */
  kept: string | null;
}

/** A gone row's words in two parts: the path its reason starts with (which gives its room up first, as every path in
 *  a list does) and the reason, which is the part a narrow row must still say whole. A reason that names another
 *  file first (the data.saf that is missing) is one part. */
export function goneParts(path: string, gone: string): { path: string | null; why: string } {
  const rest = gone.startsWith(path) ? gone.slice(path.length).trim() : "";
  return rest ? { path, why: rest } : { path: null, why: gone };
}

/** Clients, folders and projects as one list, the one opened last first. Two opened at the same moment keep the
 *  order they came in (clients before projects), so the list never shuffles between two looks. */
export function recentRows(places: readonly RecentPlaceLike[], projects: readonly RecentProjectLike[]): RecentRow[] {
  const rows: RecentRow[] = [
    ...places.map((p): RecentRow => ({ key: `place ${p.id}`, kind: p.kind, name: p.name, path: p.path, openedMs: p.openedMs, gone: p.gone, kept: p.kept ?? null })),
    ...projects.map((r): RecentRow => ({ key: `project ${r.dir}`, kind: "project", name: r.name, path: r.dir, openedMs: r.openedMs, gone: null, kept: null })),
  ];
  return rows.map((row, at) => ({ row, at })).sort((a, b) => b.row.openedMs - a.row.openedMs || a.at - b.at).map((x) => x.row);
}

export type RecentKind = "recent" | "clients" | "projects";
export const RECENT_KINDS: readonly { id: RecentKind; label: string }[] = [
  { id: "recent", label: "Recent" },
  { id: "clients", label: "Clients" },
  { id: "projects", label: "Projects" },
];

/** The rows of one of Recent's lists that hold every word typed, in a name or a path; case is not told apart. */
export function shownRows(rows: readonly RecentRow[], kind: RecentKind, typed: string): RecentRow[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  return rows.filter((r) => {
    if (kind === "clients" && r.kind === "project") return false;
    if (kind === "projects" && r.kind !== "project") return false;
    const text = `${r.name} ${r.path}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

/** In words, why a list of Recent is empty. */
export function emptyWords(kind: RecentKind, typed: string, any: boolean): string {
  if (typed.trim() && any) return "Nothing here has those words.";
  return kind === "projects" ? "Projects you open appear here." : kind === "clients" ? "Clients and folders you open appear here." : "What you open appears here.";
}

export interface OpenTab {
  key: string;
  kind: string;
  title: string;
}

/** What "Continue working" is about: a document open in a tab, else the client or project opened last, else the
 *  first start. `last`: the key of the tab that was in front before Home. */
export type Subject<T extends OpenTab = OpenTab> =
  | { kind: "document"; tab: T; unsaved: boolean; others: T[] }
  | { kind: "recent"; row: RecentRow; others: RecentRow[] }
  | { kind: "first" };

/** How many more of a kind stand as small buttons under the hero's own. */
export const OTHERS_SHOWN = 5;

export function subjectOf<T extends OpenTab>(tabs: readonly T[], last: string | null, unsaved: ReadonlySet<string>, rows: readonly RecentRow[]): Subject<T> {
  const open = tabs.filter((t) => t.kind !== "dashboard");
  if (open.length) {
    // One with unsaved work comes first when the one last in front is gone: that is the work at risk.
    const tab = open.find((t) => t.key === last) ?? open.find((t) => unsaved.has(t.key)) ?? open[open.length - 1]!;
    return { kind: "document", tab, unsaved: unsaved.has(tab.key), others: open.filter((t) => t !== tab).slice(0, OTHERS_SHOWN) };
  }
  const there = rows.filter((r) => !r.gone);
  if (there.length) return { kind: "recent", row: there[0]!, others: there.slice(1, 1 + OTHERS_SHOWN) };
  return { kind: "first" };
}

/** A tab's kind, as Home names it under the document's title. */
export function kindWords(kind: string): string {
  const words: Record<string, string> = {
    archive: "Client",
    table: "Table",
    asset: "File of a client",
    legacyfile: "File of a client",
    scene: "3D scene",
    settings: "Settings",
    servermap: "Map",
  };
  return words[kind] ?? "Document";
}

/** A count with its noun: "1 change", "3 changes". */
export const counted = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

export type ToolGroup = "quick" | "creative" | "data";
export const TOOL_GROUPS: readonly { id: ToolGroup; label: string }[] = [
  { id: "quick", label: "Quick access" },
  { id: "creative", label: "Creative tools" },
  { id: "data", label: "Data tools" },
];

/** Why a tool that works on a client is off; null when a press does something. `client`: the client it would act on. */
export const toolWhy = (needsClient: boolean, client: string | null): string | null =>
  needsClient && client === null ? "Open a client first: this works on the client in front" : null;
