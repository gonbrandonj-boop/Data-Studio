// An old client's world file: a .wld, .zon, .wtr, .mani or .env read as the client reads it, shown
// read only in the map inspector's own layers (Map, 3D, Environment, Timeline, Water, Motion) with what the selected
// object holds. There is no table session: no findings, no Fields. A client's .wld and .zon are edited in the Edit view
// (LegacyMapEdit, loaded on first use); the other views show the file as saved. Loaded on first use (route.ts).
// The 3D view of a .wld has [Studio | Game], the game's own picture of the map (LegacyMap3D); a world
// file the studio cannot read gets that view too, with the studio's words in it.
// Places are selected, moved and turned in the 3D view, and moved and sized in the 2D Map view (a drag of the selected
// place, the arrows, a box's gold corner dots and a sound's ring), as edits in the tab's own list (the Edit view's), both by useMove3D; every view draws the tab's edits over the
// file read as the server map's 3D view draws them (move3d `withBoxes`), while they are on that reading of it.

import { flushSync } from "react-dom";
import { lazy, Suspense, useEffect, useMemo, useState } from "react";
import { CircleAlert, Lock, Map as MapIcon, MapPinned, Redo2, Undo2 } from "lucide-react";
import "../media.css";
import { errorMessage, isCommandError } from "../../lib/api";
import { failureTitle, mapsApi, type LegacyMap as Read, type MapSources } from "../../lib/legacy/mapsApi";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import { useSaver } from "../../lib/savers";
import { isClientHalf } from "../../lib/drafts";
import { throughView } from "../saveAll/ready";
import { useApp } from "../../stores/app";
import { Badge, Button, EmptyState, WithReason } from "../../components/ui/primitives";
import { Map2DView } from "../world/map2d";
import { EnvTimeline, ManiPanel, WaterPanel, WorldEnvironment } from "../world/mapEnvironment";
import { buildLayers, describe, readMapValue, terrainData, type Background, type MapSel, type TerrainData, type TerrainState, type WorldDoc } from "../world/mapModel";
import { ViewTabs } from "../world/ui";
import { useGameFile } from "../gameview/GameViewSwitch";
import type { Unread } from "./LegacyMap3D";
import { fieldHeight, withBoxes, type Floor } from "./move3d";
import { useMove3D } from "./useMove3D";
import { formatCount } from "../../lib/format";
import { mapNumberOf, mapOpens, openMapEditor } from "./openMap";

const LegacyMap3D = lazy(() => import("./LegacyMap3D"));
/** A dungeon's size as the game takes it, which has no field of its own. */
const NO_FIELD = 1024;
/** A world file with nothing of the studio's own to draw (one it cannot read): the game's picture alone. */
const NOTHING = readMapValue("world", {}) as WorldDoc;
const LegacyMapEdit = lazy(() => import("./LegacyMapEdit"));
/** The 2D view has no 3D stage. */
const NO_STAGE = { current: null };

type ViewId = "map" | "3d" | "environment" | "edit";

const KIND_LABEL = { world: "Map", tacticsZones: "Tactics zones", maniMotion: "Motion", waterLayout: "Water", environmentPhases: "Timeline" } as const;

export default function LegacyMap({ archiveId, entry, tabKey }: { archiveId: number; entry: number; tabKey: string }) {
  const [read, setRead] = useState<Read | null>(null);
  const [error, setError] = useState<{ title: string; message: string } | null>(null);
  const [terrain, setTerrain] = useState<TerrainData | null>(null);
  const [terrainError, setTerrainError] = useState<string | null>(null);
  const [tab, setTab] = useState<ViewId | null>(null);
  const [selection, setSelection] = useState<MapSel | null>(null);
  const [visible, setVisible] = useState<Record<string, boolean>>({});
  const [background, setBackground] = useState<Background>("relief");
  const [zoneMap, setZoneMap] = useState<number | null>(null);
  // Bumped by a save in the Edit view: the views read the file again.
  const [version, setVersion] = useState(0);

  useEffect(() => {
    let cancelled = false;
    mapsApi
      .open(archiveId, entry)
      .then((r) => {
        if (cancelled) return;
        setRead(r);
        setError(null);
      })
      .catch((e) => {
        if (cancelled) return;
        const message = errorMessage(e);
        setError({ title: failureTitle(message, isCommandError(e) ? e.code : undefined), message });
      });
    return () => {
      cancelled = true;
    };
  }, [archiveId, entry, version]);

  // A field's heights and materials come apart from the value, as binary.
  const info = read?.view.terrain ?? null;
  useEffect(() => {
    if (!info) return;
    let cancelled = false;
    mapsApi
      .terrain(archiveId, entry)
      .then((m) => {
        if (cancelled) return;
        if (!m || m.side < 2 || m.heights.length !== m.side * m.side || m.materials.length !== m.side * m.side)
          return setTerrainError("The terrain arrived incomplete.");
        setTerrain(terrainData(m.side, m.extent, info.cell || 2, m.heights, m.materials));
      })
      .catch((e) => !cancelled && setTerrainError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [archiveId, entry, info]);

  // Map n's server map, to open this map with it (server first, then the client's own .svmap).
  const number = read && read.view.kind === "world" ? mapNumberOf(read.title) : null;
  const [sources, setSources] = useState<MapSources | null>(null);
  useEffect(() => {
    if (number === null) return;
    let live = true;
    mapsApi.sources(archiveId, number).then((s) => live && setSources(s), () => live && setSources(null));
    return () => void (live = false);
  }, [archiveId, number]);
  const withServer = mapOpens(sources);
  const noServerMap =
    number === null ? "This file's name does not start with a map's number"
    : withServer ? null
    : `There is no server map ${number}: neither the server's Data folder linked to this client nor the client holds ${number}.svmap`;

  const view = read?.view ?? null;
  const file = useMemo(() => (view ? readMapValue(view.kind, view.value) : null), [view]);
  const draft = useApp((s) => s.drafts[tabKey] as MapDraft | undefined);
  const doc = useMemo(
    () => (!file || file.kind !== "world" || (draft?.base && draft.base !== read?.sha256) ? file : withBoxes(file, draft?.ops ?? [])),
    [file, draft, read],
  );
  const lists = useMemo(() => view?.placementLists ?? [], [view]);
  const layers = useMemo(() => buildLayers(doc, lists, zoneMap), [doc, lists, zoneMap]);
  const kind = view?.kind ?? null;
  const terrainState: TerrainState = !info ? "none" : terrain ? "ready" : terrainError ? "failed" : "loading";
  // A map the studio reads only by passing over what the game would not is shown, never edited (`readOnly` says why).
  const edits = (kind === "world" || kind === "tacticsZones" || kind === "environmentPhases") && !read?.readOnly;
  const viewTabs: { value: ViewId; label: string }[] =
    kind === "world"
      ? [
          { value: "map", label: "Map" },
          { value: "3d", label: "3D" },
          { value: "environment", label: "Environment" },
        ]
      : kind === "tacticsZones"
        ? [{ value: "map", label: "Map" }]
        : kind
          ? [{ value: "environment", label: KIND_LABEL[kind] }]
          : [];
  const tabs = edits ? [...viewTabs, { value: "edit" as const, label: "Edit" }] : viewTabs;
  const current = tabs.find((t) => t.value === tab)?.value ?? tabs[0]?.value ?? "map";
  // The 2D Map view moves the selected place with the 3D view's rules and edit list; it has no stage, so no handles.
  const floor = useMemo<Floor | undefined>(() => (terrain ? (x, z) => fieldHeight(terrain, x, z) : undefined), [terrain]);
  const flat = useMove3D({
    archiveId, entry, tabKey, editable: edits && kind === "world" && current === "map", read: read?.sha256 ?? "", file: file?.kind === "world" ? file : NOTHING,
    doc: doc?.kind === "world" ? doc : NOTHING, layers, visible, selection, onSelect: setSelection, stage: NO_STAGE, floor, boxes: true,
  });
  // A size dragged on the 2D view is drawn as it goes (the hook's own picture of the row).
  const sizing = flat.doc !== (doc?.kind === "world" ? doc : NOTHING);
  const layers2d = useMemo(() => (sizing ? buildLayers(flat.doc, lists, zoneMap) : layers), [sizing, flat.doc, lists, zoneMap, layers]);
  // What the studio says of a file it cannot draw; the game may still draw it.
  const unread: Unread | null = error ?? (read && !doc ? { title: "Nothing can be drawn", message: null } : null);
  // Save all: the edits are saved from the Edit view, which is shown for it.
  useSaver(edits && current !== "edit" ? tabKey : null, (say, stopped) =>
    throughView(tabKey, () => flushSync(() => setTab("edit")), () => setTab(tab), say, stopped),
  );
  const gameFile = useGameFile(archiveId, entry, unread !== null || current === "3d");

  if (unread && gameFile && "map" in gameFile)
    return (
      <Suspense fallback={<div className="p-6 text-sm text-text-2">Loading the 3D view…</div>}>
        <LegacyMap3D archiveId={archiveId} entry={entry} file={gameFile} side={NO_FIELD} doc={NOTHING} terrain={null} terrainState="none" layers={[]} selection={null} scene="worldView" fitKey={`${archiveId}:${entry}`} unread={unread} editable={false} read="" asRead={NOTHING} onSelect={setSelection} />
      </Suspense>
    );
  if (error)
    return (
      <EmptyState icon={CircleAlert} title={error.title}>
        <span data-selectable>{error.message}</span>
      </EmptyState>
    );
  if (!read || !view) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  if (!doc) return <EmptyState icon={CircleAlert} title="Nothing can be drawn" />;

  const described = selection ? describe(doc, selection, lists) : null;
  const fitKey = `${archiveId}:${entry}`;
  let body: React.ReactNode = null;
  if (current === "edit" && edits)
    body = (
      <Suspense fallback={<div className="p-6 text-sm text-text-2">Loading the editor…</div>}>
        <LegacyMapEdit archiveId={archiveId} entry={entry} tabKey={tabKey} onSaved={() => setVersion((v) => v + 1)} />
      </Suspense>
    );
  else if (current === "map" && (doc.kind === "world" || doc.kind === "tacticsZones"))
    body = (
      <Map2DView
        view={view}
        doc={doc}
        layers={layers2d}
        visible={visible}
        onVisible={(id, on) => setVisible((v) => ({ ...v, [id]: on }))}
        selection={selection}
        onSelect={setSelection}
        terrain={terrain}
        terrainState={terrainState}
        background={background}
        onBackground={setBackground}
        zoneMap={zoneMap}
        onZoneMap={setZoneMap}
        fitKey={doc.kind === "tacticsZones" ? `${fitKey}:${zoneMap ?? "all"}` : fitKey}
        onMove={doc.kind === "world" && flat.movable ? (dx, dz, snap) => void flat.move({ dx, dy: 0, dz, turn: 0, ...(snap && { snap }) }) : undefined}
        onKey={doc.kind === "world" ? (e) => (flat.movable || e.ctrlKey || e.metaKey) && flat.key(e) : undefined}
        grips={doc.kind === "world" ? flat.grips : null}
        onSize={doc.kind === "world" && flat.grips ? flat.size : undefined}
      />
    );
  else if (current === "3d" && doc.kind === "world")
    body = (
      <Suspense fallback={<div className="p-6 text-sm text-text-2">Loading the 3D view…</div>}>
        <LegacyMap3D archiveId={archiveId} entry={entry} file={gameFile} tabKey={tabKey} editable={edits} read={read.sha256} onSelect={setSelection} asRead={file as WorldDoc} side={info?.extent || NO_FIELD} doc={doc} terrain={terrain} terrainState={terrainState} layers={layers} selection={selection} scene={view.scene} fitKey={fitKey} />
      </Suspense>
    );
  else if (doc.kind === "world") body = <WorldEnvironment doc={doc} terrainInfo={view.terrain} selection={selection} onSelect={setSelection} />;
  else if (doc.kind === "environmentPhases") body = <EnvTimeline doc={doc} selection={selection} onSelect={setSelection} />;
  else if (doc.kind === "waterLayout") body = <WaterPanel doc={doc} />;
  else if (doc.kind === "maniMotion") body = <ManiPanel doc={doc} />;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="media-header">
        <div className="media-file">
          <MapIcon size={20} strokeWidth={1.6} />
          <div>
            <span className="text-2xs text-text-2">Old client's {KIND_LABEL[view.kind].toLowerCase()}</span>
            <span className="media-title" title={read.title} data-selectable>{read.title}</span>
          </div>
        </div>
        <div className="media-stat">
          <span className="text-2xs text-text-3">Read as</span>
          <span className="truncate font-mono text-xs text-text-0" data-selectable>
            {read.layout}
          </span>
        </div>
        {/* Inside the server map's own tab the button would only lead back to it. */}
        {view.kind === "world" && !isClientHalf(tabKey) && (
          <WithReason reason={noServerMap}>
            <Button icon={MapPinned} disabled={noServerMap !== null} onClick={() => number !== null && void openMapEditor(archiveId, number)} title={noServerMap ? undefined : `Opens server map ${number} with this map in its 3D view: the linked server's own first, else the client's`}>
              Open with the server map
            </Button>
          </WithReason>
        )}
        {!edits && (
          <Badge tone="warn" title={read.readOnly ?? "Read as the client reads it; only a client's .wld, .env and TacticsZone.zon are edited"}>
            <Lock size={10} className="mr-1" /> Read-only
          </Badge>
        )}
      </div>
      {[...read.notes, ...(terrainError ? [`Terrain: ${terrainError}`] : [])].map((n) => (
        <div key={n} className="flex items-center gap-1.5 border-b border-line bg-warn/5 px-4 py-1.5 text-2xs text-text-1" data-selectable>
          <CircleAlert size={12} className="shrink-0 text-warn" /> {n}
        </div>
      ))}
      {tabs.length > 1 && (
        <div className="flex items-center gap-2 border-b border-line px-3 py-1">
          <ViewTabs value={current} options={tabs} onChange={setTab} label="Map views" />
          {/* The 2D view's moves: the tab's edits, as the 3D view and the Edit view count them. */}
          {current === "map" && kind === "world" && (
            <div className="ml-auto flex min-w-0 items-center gap-2">
              {flat.why && (
                <span className="min-w-0 max-w-[28rem] truncate text-2xs text-text-2" title={flat.why} role="note">
                  {flat.why}
                </span>
              )}
              <span className="shrink-0 text-2xs text-text-2" role="status">
                {flat.edits ? `${formatCount(flat.edits)} edit${flat.edits === 1 ? "" : "s"}, not saved: Save is in the Edit view` : "No edits"}
              </span>
              <Button icon={Undo2} disabled={!flat.edits || flat.busy} onClick={flat.undo} title="Takes the last edit back (Ctrl+Z)">
                Undo
              </Button>
              {flat.redos > 0 && <Button icon={Redo2} disabled={flat.busy} onClick={flat.redo} title="Makes the edit Undo took back again (Ctrl+Y)">Redo</Button>}
            </div>
          )}
        </div>
      )}
      <div className="flex min-h-0 flex-1">
        <div className="min-w-0 flex-1">{body}</div>
        {described && (
          <aside className="media-inspector" aria-label="Properties">
            <div className="border-b border-line px-3 py-2">
              <div className="truncate text-sm font-semibold text-text-0" title={described.title}>{described.title}</div>
              <div className="truncate text-2xs text-text-3">{described.subtitle}</div>
            </div>
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 px-4 py-3 text-xs">
              {described.values.map(([k, v]) => (
                <div key={k} className="contents">
                  <dt className="text-text-2">{k}</dt>
                  <dd className="min-w-0 truncate text-right font-mono text-text-0 tabular" title={v} data-selectable>
                    {v}
                  </dd>
                </div>
              ))}
            </dl>
          </aside>
        )}
      </div>
    </div>
  );
}
