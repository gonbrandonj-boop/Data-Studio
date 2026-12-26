// The Maps page of an old client: every map of the client and its linked server, one row per number, with the
// client's name for it, its client half (world\<n>.wld) and its server half (.svmap: the server's first, then the
// client's own, legacy/map_sources.rs). A row opens the map's editor: the server map's 3D page when there is a .svmap,
// else the .wld page. Loaded on first use (route.ts).

import { useEffect, useState } from "react";
import { Search } from "lucide-react";
import { Banner } from "../../components/ui/Banner";
import { Badge, TextInput, cx } from "../../components/ui/primitives";
import { errorMessage } from "../../lib/api";
import { mapsApi, type MapRow } from "../../lib/legacy/mapsApi";
import { worldApi } from "../../lib/legacy/worldApi";
import { useHeld } from "../../lib/useKept";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { findMaps } from "./findMaps";
import { openMapEditor, showWorldTab } from "./openMap";
import { isRed, proofApi, type WalkedRow } from "../servermap/proof/proofApi";
import { whenText } from "../servermap/worldWords";

/** A map's "walked since edit" mark (proof/ProofTools.tsx): red after an edit of its walls, areas, portals or ground. */
function walkedBadge(row: WalkedRow | undefined) {
  if (!row) return null;
  if (row.problem) return <Badge tone="warn" title={row.problem}>Walked mark unread</Badge>;
  const m = row.mark;
  if (!m || m.edited === null) return null;
  return isRed(m)
    ? <Badge tone="err" title={`${m.what.join(", ")} changed on ${whenText(m.edited)}; nobody said they walked it since`}>Not walked</Badge>
    : <Badge tone="ok" title={`Walked after its last edit${m.walked !== null ? `, on ${whenText(m.walked)}` : ""}`}>Walked</Badge>;
}

/** A map's server half, as its row says it. None is the common case of a client with no server linked: it is said
 *  quietly on the row and once above the list, not as a warning on every line. */
function serverHalf(m: MapRow): { text: string; className: string; title: string } {
  if (m.server) return { text: "Server map", className: "text-gold", title: m.server };
  if (m.clientSvmap != null) return { text: "Client's .svmap", className: "text-text-1", title: "The linked server has no map with this number, or no server is linked" };
  return { text: "none", className: "text-text-3", title: "Neither the server nor the client has a .svmap for this map: it opens on the client's ground" };
}

// The list's columns: number, name with its marks, ground, server half, and the word a pointed-at line shows.
const COLUMNS = "grid grid-cols-[56px_minmax(0,1fr)_64px_120px_40px] items-center gap-3 px-4";

async function open(archiveId: number, m: MapRow): Promise<void> {
  if (m.server || m.clientSvmap != null) {
    if (await openMapEditor(archiveId, m.number)) return;
  }
  if (m.wld != null) showWorldTab(archiveId, m.wld, `world\\${m.number}.wld`);
  else useApp.getState().toast("warn", `Map ${m.number} has no files any more`);
}

export default function LegacyMaps({ archiveId }: { archiveId: number }) {
  // A save, a refresh or a newly linked server reads the list again.
  const archive = useApp((s) => s.archives[archiveId]);
  const server = useSetups((s) => s[archiveId]?.server?.path);
  const [maps, setMaps] = useState<MapRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useHeld(`legacy-maps:${archiveId}`, "");
  const [walked, setWalked] = useState<Map<number, WalkedRow>>(new Map());
  const [walkedProblem, setWalkedProblem] = useState<string | null>(null);
  // The maps holding edits that were not saved when the studio last stopped (world_unsaved.rs): opening one offers them.
  const [unsaved, setUnsaved] = useState<Set<number>>(new Set());

  useEffect(() => {
    let live = true;
    mapsApi.list(archiveId).then(
      (rows) => live && (setMaps(rows), setError(null)),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, archive, server]);
  useEffect(() => {
    let live = true;
    proofApi.walkedList(archiveId).then(
      (rows) => live && (setWalked(new Map(rows.map((r) => [r.number, r]))), setWalkedProblem(null)),
      (e: unknown) => live && setWalkedProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, archive]);

  useEffect(() => {
    let live = true;
    // Not read: no mark here, and the map itself still offers them when it opens.
    worldApi.unsavedList(archiveId).then((numbers) => live && setUnsaved(new Set(numbers)), () => live && setUnsaved(new Set()));
    return () => void (live = false);
  }, [archiveId, archive]);

  if (error !== null) return <div className="p-4"><Banner tone="err" title="The maps could not be listed">{error}</Banner></div>;
  if (!maps) return <p className="px-4 py-2 text-sm text-text-2">Listing…</p>;
  const shown = findMaps(maps, text);
  const noHalf = maps.length > 0 && maps.every((m) => !m.server && m.clientSvmap == null);
  const run = (m: MapRow) => void open(archiveId, m).catch((e: unknown) => useApp.getState().toast("error", errorMessage(e)));
  return (
    <div className="flex min-h-full flex-col">
      <div className="flex min-h-10 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-4 py-1.5">
        <div className="relative w-[280px] max-w-full">
          <Search size={13} className="absolute top-1/2 left-2 -translate-y-1/2 text-text-3" />
          <TextInput className="w-full pl-7" placeholder="Find by number or name" value={text} onChange={(e) => setText(e.target.value)} aria-label="Find a map by number or name" />
        </div>
        <span className="shrink-0 text-xs text-text-2 tabular">{shown.length === maps.length ? `${maps.length} maps` : `${shown.length} of ${maps.length} maps`}</span>
        <p className="min-w-0 flex-1 text-right text-xs text-text-2">
          {noHalf
            ? server ? "No map has a .svmap, on the server or in the client: each opens on the client's ground." : "No server folder is linked and the client has no .svmap: each map opens on its ground."
            : "A map opens on the server's map when the server has it, else on the client's own."}
        </p>
      </div>
      {walkedProblem && <p role="note" className="border-b border-line px-4 py-1.5 text-xs text-warn">Which maps were walked since their last edit cannot be read: {walkedProblem}</p>}
      <div aria-hidden className={cx(COLUMNS, "sticky top-0 z-[1] h-[31px] shrink-0 border-b border-line bg-[var(--grid-head)] text-2xs font-semibold text-text-1")}>
        <span className="text-right">Map</span>
        <span>Name</span>
        <span>Ground</span>
        <span>Server half</span>
        <span />
      </div>
      {shown.length === 0 && <p className="px-4 py-2 text-sm text-text-2">{maps.length ? "No map has this number or name." : "This client has no maps."}</p>}
      <ul>
        {shown.map((m) => {
          const half = serverHalf(m);
          return (
            <li key={m.number} className="border-b border-line">
              {/* The whole line opens its map: one click, or Enter on it. */}
              <button type="button" aria-label={`Open map ${m.number}, ${m.name}`} className={cx(COLUMNS, "group h-8 w-full text-left text-sm hover:bg-bg-2 focus-visible:bg-bg-2")} onClick={() => run(m)}>
                <span className="text-right font-mono text-xs text-text-2 tabular">{m.number}</span>
                <span className="flex min-w-0 items-center gap-2">
                  <span className="truncate text-text-0">{m.name}</span>
                  {walkedBadge(walked.get(m.number))}
                  {unsaved.has(m.number) && <Badge tone="warn" title="Edits of this map were not saved when the studio last stopped. They are kept: open the map to bring them back or drop them">Unsaved edits kept</Badge>}
                </span>
                <span className={cx("font-mono text-xs", m.wld != null ? "text-text-2" : "text-warn")} title={m.wld != null ? `world\\${m.number}.wld` : "The client has no ground for this map"}>
                  {m.wld != null ? ".wld" : "none"}
                </span>
                <span className={cx("truncate text-xs", half.className)} title={half.title}>{half.text}</span>
                <span aria-hidden className="text-right text-xs text-text-2 opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100">Open</span>
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
