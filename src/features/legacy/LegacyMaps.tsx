// The Maps page of an old client: every map of the client and its linked server, one row per number, with the
// client's name for it, its client half (world\<n>.wld) and its server half (.svmap: the server's first, then the
// client's own, legacy/map_sources.rs). A row opens the map's editor: the server map's 3D page when there is a .svmap,
// else the .wld page. Loaded on first use (route.ts).

import { useEffect, useState } from "react";
import { Search } from "lucide-react";
import { Banner } from "../../components/ui/Banner";
import { Badge, Button, TextInput } from "../../components/ui/primitives";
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

function serverHalf(m: MapRow): { text: string; tone: "gold" | "neutral" | "warn"; title: string } {
  if (m.server) return { text: "Server map", tone: "gold", title: m.server };
  if (m.clientSvmap != null) return { text: "Client's .svmap", tone: "neutral", title: "The linked server has no map with this number, or no server is linked" };
  return { text: "No .svmap", tone: "warn", title: "Neither the server nor the client has a .svmap for this map" };
}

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

  if (error !== null) return <Banner tone="err" title="The maps could not be listed">{error}</Banner>;
  if (!maps) return <p className="py-1 text-sm text-text-2">Listing…</p>;
  const shown = findMaps(maps, text);
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-text-2">
        Every map of the client{server ? " and its linked server" : ""}. A map opens on the server's map when the server has it, else on the client's own.
      </p>
      <div className="relative w-[360px] max-w-full">
        <Search size={13} className="absolute top-1/2 left-2 -translate-y-1/2 text-text-3" />
        <TextInput className="w-full pl-7" placeholder="Find by number or name" value={text} onChange={(e) => setText(e.target.value)} aria-label="Find a map by number or name" />
      </div>
      {walkedProblem && <p role="note" className="text-xs text-warn">Which maps were walked since their last edit cannot be read: {walkedProblem}</p>}
      {shown.length === 0 && <p className="py-1 text-sm text-text-2">{maps.length ? "No map has this number or name." : "This client has no maps."}</p>}
      <ul className="divide-y divide-line">
        {shown.map((m) => {
          const half = serverHalf(m);
          return (
            <li key={m.number} className="flex items-center gap-3 py-1.5 pr-2 text-sm">
              <span className="w-16 shrink-0 text-text-0 tabular">Map {m.number}</span>
              <span className="min-w-0 flex-1 truncate text-text-1">{m.name}</span>
              <Badge tone={m.wld != null ? "neutral" : "warn"} title={m.wld != null ? `world\\${m.number}.wld` : "The client has no ground for this map"}>
                {m.wld != null ? ".wld" : "No .wld"}
              </Badge>
              <Badge tone={half.tone} title={half.title}>{half.text}</Badge>
              {walkedBadge(walked.get(m.number))}
              {unsaved.has(m.number) && <Badge tone="warn" title="Edits of this map were not saved when the studio last stopped. They are kept: open the map to bring them back or drop them">Unsaved edits kept</Badge>}
              <Button aria-label={`Open map ${m.number}`} onClick={() => void open(archiveId, m).catch((e: unknown) => useApp.getState().toast("error", errorMessage(e)))}>
                Open
              </Button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
