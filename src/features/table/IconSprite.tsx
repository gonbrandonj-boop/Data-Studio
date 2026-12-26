import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ImageOff } from "lucide-react";
import { type IconCell } from "../../lib/api";
import { useApp } from "../../stores/app";
import { useIconChanges } from "./iconSource";
import { useAnnounce } from "./Announcer";
import { atlasCache, type Atlas } from "./atlases";
import { iconStyle, inSheet } from "./icons";

// The client the open editor's table came from: its atlases are read from that client. Null: a file of the disk.
let client: number | null = null;

/** Why a table without a client of its own has no icons. */
const NO_CLIENT = "Open this table from its client to see icons";

// One fetch per atlas file (and fallback) while the client they come from stays the same (across tab switches); a failure
// is kept with its reason until archives open or close, the project changes, or a picker opens, so it costs one call, not
// one per row.
const atlases = atlasCache({
  load: (file, fallback) =>
    client !== null ? invoke<ArrayBuffer>("legacy_icon_atlas", { archiveId: client, file, fallback }) : Promise.reject(new Error(NO_CLIENT)),
  url: (png) => URL.createObjectURL(new Blob([png], { type: "image/png" })),
  revoke: (url) => URL.revokeObjectURL(url),
});

// The client, its index and its change list's icon files the cached atlases were read from: a save gives the client a
// new index, and a change of a file under interface\icon (an icon replaced, a sheet imported, either taken back) new
// pictures.
let source: string | null = null;

/** Failed atlases are fetched again (and their sprites redrawn): a picker that opens asks once more. */
export function retryIconAtlases(): void {
  atlases.retryFailed();
  for (const cache of named.values()) cache.retryFailed();
}

/** An editor's atlases: kept while its table's old client and that client's index stay the same, so a tab shown again
 *  draws at once; failed ones asked again when the editor mounts, archives open or close or the project (its keys, its
 *  layouts folder) changes. Each editor tells its first failure once. */
export function useIconAtlases(tableId: number): void {
  const archives = useApp((s) => s.archives);
  const project = useApp((s) => s.project);
  const from = useApp((s) => { const t = s.tables[tableId]; return t && s.archives[t.archiveId]?.client ? t.archiveId : null; });
  const sha = useApp((s) => (from === null ? "" : (s.archives[from]?.client?.indexSha256 ?? "")));
  const changed = useIconChanges((s) => (from === null ? "" : (s[from] ?? "")));
  useEffect(() => {
    client = from;
    const next = `${from}|${sha}|${changed}`;
    if (next === source) return atlases.rearm();
    source = next;
    atlases.clear();
  }, [from, sha, changed]);
  useEffect(retryIconAtlases, [archives, project]);
}

/** Why the first of these cells' atlases failed, if one did (the icon picker says it once, at its top). */
export function useAtlasFailure(cells: IconCell[]): string | undefined {
  const list: Atlas[] = [...new Set(cells.map((c) => atlases.get(c)))];
  const [, bump] = useState(0);
  const done = list.map((a) => a.done).join();
  useEffect(() => {
    const f = () => bump((n) => n + 1);
    list.forEach((a) => a.on.add(f));
    if (list.map((a) => a.done).join() !== done) f(); // one settled between render and this effect
    return () => list.forEach((a) => void a.on.delete(f));
  });
  return list.find((a) => a.error !== undefined)?.error;
}

// The atlases of a client named outright, for a place that shows one client's icons whatever editor is open (the
// Shelf under the page): the editor's own atlases above are of the table in front, which may be another client's.
const named = new Map<number, ReturnType<typeof atlasCache>>();
// How many places show each: the Shelf and the Lineup can show one client at a time, and one closing leaves the other's.
const users = new Map<number, number>();
const namedOf = (from: number) => {
  let cache = named.get(from);
  if (!cache) {
    cache = atlasCache({
      load: (file, fallback) => invoke<ArrayBuffer>("legacy_icon_atlas", { archiveId: from, file, fallback }),
      url: (png) => URL.createObjectURL(new Blob([png], { type: "image/png" })),
      revoke: (url) => URL.revokeObjectURL(url),
    });
    named.set(from, cache);
  }
  return cache;
};

/** For the place that draws `IconSprite` with `from`: that client's atlases are read again when its index or the icon
 *  files of its change list are others, and let go when the place closes or shows another client. */
export function useClientIcons(from: number | null): void {
  const sha = useApp((s) => (from === null ? "" : (s.archives[from]?.client?.indexSha256 ?? "")));
  const changed = useIconChanges((s) => (from === null ? "" : (s[from] ?? "")));
  const was = useRef<string | null>(null);
  useEffect(() => {
    if (from === null) return;
    const now = `${sha}|${changed}`;
    if (was.current !== null && was.current !== now) named.get(from)?.clear();
    was.current = now;
  }, [from, sha, changed]);
  useEffect(() => {
    if (from === null) return;
    users.set(from, (users.get(from) ?? 0) + 1);
    return () => {
      const left = (users.get(from) ?? 1) - 1;
      was.current = null;
      if (left > 0) return void users.set(from, left);
      users.delete(from);
      named.get(from)?.clear();
      named.delete(from);
    };
  }, [from]);
}

/** A cell of its atlas. A failed atlas leaves a placeholder whose title is the reason; outside a picker (`quiet`) the
 *  first failure in an editor is also a toast, once. `from`: the client whose atlas it is, named outright
 *  (`useClientIcons`); left out, the client of the table in front. */
export function IconSprite(p: { cell: IconCell; size: number; label: string; quiet?: boolean; showInitial?: boolean; from?: number }) {
  const cache = p.from === undefined ? atlases : namedOf(p.from);
  const a = cache.get(p.cell);
  const [, bump] = useState(0);
  const seen = a.done;
  useEffect(() => {
    const f = () => bump((n) => n + 1);
    a.on.add(f);
    if (a.done !== seen) f();
    return () => void a.on.delete(f);
  }, [a, seen]);
  const announce = useAnnounce();
  useEffect(() => {
    if (a.error === undefined || p.quiet || !cache.reportOnce()) return;
    // A table file with no project open: there is no client to take icons from.
    const why = p.from === undefined && client === null ? NO_CLIENT : a.error;
    announce(why); // every message is also announced
    useApp.getState().toast("warn", why);
  }, [a.error, p.quiet, announce]);
  // An icon past the sheet's last one has no picture: the sheet is not drawn again from its top for it.
  const outside = a.url && !inSheet(p.cell, a.size) ? `interface\\icon\\${p.cell.file} has no icon there: it ends before this one` : undefined;
  if (!a.url || outside) {
    const why = outside ?? a.error;
    const initial = p.showInitial && p.label.trim().match(/^./u)?.[0];
    return (
      <span aria-hidden="true" title={why ?? "loading the icon"} className="inline-grid shrink-0 place-items-center rounded-xs bg-bg-3/60 font-sans font-medium text-text-3" style={{ width: p.size, height: p.size }}>
        {why && (initial || <ImageOff size={Math.min(16, p.size - 4)} strokeWidth={1.5} />)}
      </span>
    );
  }
  // Beside the name it draws, the icon says nothing more: with no label it is kept from a screen reader, not an image with no name.
  const named = p.label ? ({ role: "img", "aria-label": p.label } as const) : ({ "aria-hidden": true } as const);
  return <span {...named} className="inline-block shrink-0" style={{ width: p.size, height: p.size, backgroundImage: `url(${a.url})`, backgroundRepeat: "no-repeat", ...iconStyle(p.cell, p.size, a.size) }} />;
}
