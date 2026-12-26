// An old client's names as the startup chunk needs them (split from tree.ts): the clients among
// dropped files, a client's and its files' tab titles, and the archives a project's lists take. Pure: no React, no Tauri.

/** The first old client among dropped files: its data.sah, data.saf or data.spk. */
export const clientPath = (paths: string[]): string | null => paths.find((p) => /\.(sah|saf|spk)$/i.test(p)) ?? null;

/** A client's tab: its folder's name, then the file (`EP8 · data.sah`). */
export function clientTitle(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length > 1 ? `${parts[parts.length - 2]} · ${parts[parts.length - 1]}` : path;
}

/** The old clients among dropped files, one per folder (its data.sah or data.saf, whichever came first). */
export function clientPaths(paths: string[]): string[] {
  const folderOf = (p: string) => p.replace(/[\\/][^\\/]*$/, "").toLowerCase();
  const seen = new Set<string>();
  return paths.filter((p) => clientPath([p]) && !seen.has(folderOf(p)) && seen.add(folderOf(p)));
}

/** An editor tab's title: the file's name, after its client's name when it is an old client's (`EP8 · fire.dds`). */
export function assetTitle(client: string | undefined, title: string): string {
  const name = title.split(/[\\/]/).pop() ?? title;
  return client ? `${client} · ${name}` : name;
}
