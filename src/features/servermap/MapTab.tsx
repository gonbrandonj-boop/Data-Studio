// A server map's tab: the table editor, with the map in 3D in the grid's place. The choice between the two is remembered.

import { lazy, Suspense, useEffect, useState } from "react";
import { Box, FolderOpen } from "lucide-react";
import { useApp } from "../../stores/app";
import { Button, cx, EmptyState, WithReason } from "../../components/ui/primitives";
import { Loading } from "../AssetTab";
import { TableEditor } from "../TableEditor";
import { openClient } from "../legacy/actions";
import { GameViewSwitch, useNoGameView } from "../gameview/GameViewSwitch";
import { groundClient } from "./groundClient";

const MapPage = lazy(() => import("./MapPage"));

type Mode = "3D" | "Table";
const STORED = "studio.serverMaps";
const chosen = (): Mode => {
  try {
    return localStorage.getItem(STORED) === "Table" ? "Table" : "3D";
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
  const mode = picked ?? (drawn ? first : "Table");
  const [refused, setRefused] = useState<string | null>(null); // why this map has no 3D view
  const pick = (to: Mode) => {
    choose(to);
    setMode(to);
  };
  const on = mode === "3D" && !refused;
  const project = useApp((s) => s.project !== null);
  // The 3D box shows the game's textured picture, or the studio's plain one; not remembered, so a map opens as the game.
  const [gameChosen, setGame] = useState(true);
  const noGame = useNoGameView(on && project), game = gameChosen && noGame === null;
  const tools = (
    <div className="flex min-w-0 items-center gap-2">
      <div role="group" aria-label="Show the map in" className="flex shrink-0 gap-0.5 rounded-sm border border-line bg-bg-0 p-0.5">
        {(["3D", "Table"] as const).map((m) => {
          const now = (m === "3D") === on;
          return (
            <WithReason key={m} reason={m === "3D" ? refused : null}>
              <button type="button" aria-pressed={now} disabled={m === "3D" && refused !== null} onClick={() => pick(m)} className={cx("h-6 rounded-xs px-3 text-sm font-medium disabled:cursor-not-allowed disabled:text-text-3", now ? "bg-gold text-gold-ink" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}>
                {m}
              </button>
            </WithReason>
          );
        })}
      </div>
      {on && project && <GameViewSwitch game={game} why={noGame} onGame={setGame} />}
      {refused && <p role="status" className="line-clamp-2 text-xs text-warn" title={refused}>{refused}</p>}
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
              <MapPage tableId={tableId} archiveId={archiveId} e={e} tools={tools} onRefused={setRefused} game={game} onStudio={() => setGame(false)} />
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
