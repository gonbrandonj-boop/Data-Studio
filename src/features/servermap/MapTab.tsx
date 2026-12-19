// A server map's tab: the table editor, with the map in 3D in the grid's place, and the client's world\<n>.wld as its
// other half. "Client map" shows that file's own page (its 2D map, Edit view and more) on this tab's client edits, so
// the map has one tab: its Save stages both halves (clientHalf.ts). The choice between the views is remembered.

import { lazy, Suspense, useEffect, useMemo, useState } from "react";
import { clientKey } from "../../lib/drafts";
import { mapsApi } from "../../lib/legacy/mapsApi";
import { mapNumberOf } from "../legacy/mapSources";
import { giveHalf } from "./clientHalf";
import { Box, FolderOpen } from "lucide-react";
import { useApp } from "../../stores/app";
import { Button, cx, EmptyState, WithReason } from "../../components/ui/primitives";
import { Loading } from "../AssetTab";
import { TableEditor } from "../TableEditor";
import { openClient } from "../legacy/actions";
import { GameViewSwitch, useNoGameView } from "../gameview/GameViewSwitch";
import { groundClient } from "./groundClient";
import { useWorldRecord } from "./useWorldRecord";

const MapPage = lazy(() => import("./MapPage"));
const LegacyMap = lazy(() => import("../legacy/LegacyMap"));

type Mode = "3D" | "Table" | "Client map";
const STORED = "studio.serverMaps";
const chosen = (): Mode => {
  try {
    const kept = localStorage.getItem(STORED);
    return kept === "Table" || kept === "Client map" ? kept : "3D";
  } catch {
    return "3D";
  }
};
const choose = (mode: Mode) => {
  try {
    localStorage.setItem(STORED, mode);
  } catch {
    // Not remembered, then.
  }
};

export default function MapTab({ tableId }: { tableId: number }) {
  // An old client's map stands on that client's own ground, and a map of an old server's Data folder on the client linked
  // to that folder; any other map has none.
  const own = useApp((s) => s.tables[tableId]?.archiveId ?? 0), client = useApp((s) => !!s.archives[own]?.client);
  const opened = useApp((s) => Object.keys(s.archives).join());
  const [linked, setLinked] = useState<{ linked: boolean; client: number | null } | null>(null);
  useEffect(() => {
    let live = true;
    if (!client) groundClient(tableId).then((l) => live && setLinked(l), () => live && setLinked({ linked: false, client: null }));
    return () => void (live = false);
  }, [tableId, client, opened]);
  const drawn = client || !!linked?.linked, archiveId = client ? own : (linked?.client ?? null);
  const [first] = useState(chosen), [picked, setMode] = useState<Mode | null>(null);
  // The client's world\<n>.wld: this tab's client half.
  const title = useApp((s) => s.tables[tableId]?.title ?? ""), number = mapNumberOf(title);
  const [wld, setWld] = useState<number | null>(null);
  useEffect(() => {
    let live = true;
    setWld(null);
    if (archiveId !== null && number !== null) mapsApi.world(archiveId, number).then((at) => live && setWld(at), () => undefined);
    return () => void (live = false);
  }, [archiveId, number, opened]);
  useEffect(() => void (archiveId !== null && wld !== null && giveHalf(tableId, { archiveId, entry: wld, title: `world\\${number}.wld` })), [tableId, archiveId, wld, number]);
  // The map's history is kept once it is known which client the map is of.
  const known = number !== null && (client || linked !== null);
  useWorldRecord(useMemo(() => (known ? { tableId, archiveId, entry: wld } : null), [known, tableId, archiveId, wld]));
  const modes: Mode[] = wld !== null ? ["3D", "Table", "Client map"] : ["3D", "Table"];
  const wanted = picked ?? (drawn ? first : "Table");
  const mode = modes.includes(wanted) ? wanted : "Table";
  const [refused, setRefused] = useState<string | null>(null); // why this map has no 3D view
  const pick = (to: Mode) => {
    choose(to);
    setMode(to);
  };
  const on = mode === "3D" && !refused;
  // The 3D box shows the game's textured picture, or the studio's own; not remembered, so a map opens as the game. An old
  // client opens with no other setup, so the switch is always there.
  const [gameChosen, setGame] = useState(true);
  const noGame = useNoGameView(on), game = gameChosen && noGame === null;
  const tools = (
    <div className="flex min-w-0 items-center gap-2">
      <div role="group" aria-label="Show the map in" className="flex shrink-0 gap-0.5 rounded-sm border border-line bg-bg-0 p-0.5">
        {modes.map((m) => {
          const now = m === "3D" ? on : m === "Table" ? mode === "Table" || (mode === "3D" && !on) : mode === m;
          return (
            <WithReason key={m} reason={m === "3D" ? refused : null}>
              <button type="button" aria-pressed={now} title={m === "Client map" ? `The client's world\\${number}.wld: its own views, with this tab's edits` : undefined} disabled={m === "3D" && refused !== null} onClick={() => pick(m)} className={cx("h-6 rounded-xs px-3 text-sm font-medium disabled:cursor-not-allowed disabled:text-text-3", now ? "bg-gold text-gold-ink" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}>
                {m}
              </button>
            </WithReason>
          );
        })}
      </div>
      {on && <GameViewSwitch game={game} why={noGame} onGame={setGame} />}
      {refused && <p role="status" className="line-clamp-2 text-xs text-warn" title={refused}>{refused}</p>}
    </div>
  );
  if (mode === "Client map" && archiveId !== null && wld !== null)
    return (
      // The tab's box is not a flex column, so the page takes its whole height and the .wld page the rest of it.
      <div className="flex h-full min-h-0 flex-col">
        <div className="flex items-center gap-2 border-b border-line px-3 py-2">{tools}</div>
        <div className="min-h-0 flex-1">
          <Suspense fallback={<Loading />}>
            <LegacyMap archiveId={archiveId} entry={wld} tabKey={clientKey(tableId)} />
          </Suspense>
        </div>
      </div>
    );
  return (
    <TableEditor
      tableId={tableId}
      stage={{
        on,
        tools,
        body: (e) =>
          drawn ? (
            <Suspense fallback={<Loading />}>
              <MapPage tableId={tableId} archiveId={archiveId} e={e} tools={tools} onRefused={setRefused} game={game} onStudio={() => setGame(false)} views={{ modes: modes.filter((m) => m !== "3D"), pick: (m) => pick(m as Mode), setGame, gameWhy: noGame }} />
            </Suspense>
          ) : !client && linked === null ? (
            <Loading />
          ) : (
            <div className="relative min-h-0 flex-1">
              <div className="absolute top-3 left-3">{tools}</div>
              <EmptyState
                icon={Box}
                title="Open this map from its client to see it in 3D"
                action={<Button icon={FolderOpen} onClick={() => void openClient()}>Open a client…</Button>}
              />
            </div>
          ),
      }}
    />
  );
}
