// [Studio | Game] in the map's tool row: the 3D box shows the studio's own picture of the map or the game's,
// drawn by the view tool. Game is greyed where it cannot run, and the reason is said beside it (a tooltip alone was
// read as "Game crossed out").

import { useEffect, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { cx, WithReason } from "../../components/ui/primitives";
import { askAgainIn, gameViewBlocked, type GameFileAnswer } from "./gameView";

/** Why Game cannot run; null: it can, or it is not known yet (the service refuses then itself). Asked only while `wanted`:
 *  without a running tool it asks the tool for its build (up to 5 s). */
export function useNoGameView(wanted: boolean): string | null {
  const [why, setWhy] = useState<string | null>(null);
  useEffect(() => {
    if (!wanted) return;
    let live = true;
    api.gameViewInfo().then(
      (info) => live && setWhy(gameViewBlocked(info.build)),
      (e: unknown) => live && setWhy(errorMessage(e)),
    );
    return () => void (live = false);
  }, [wanted]);
  return why;
}

/** The old-client page's world file as the game view takes it (`game_view_file`): its map and note, or why
 *  the game draws none of it; null while asked. Asked only while `wanted`, and again while its client is being saved. */
export function useGameFile(archiveId: number, entry: number, wanted: boolean): GameFileAnswer {
  const [file, setFile] = useState<GameFileAnswer>(null);
  const [ask, setAsk] = useState(0);
  useEffect(() => {
    if (!wanted) return;
    let live = true, timer: ReturnType<typeof setTimeout> | undefined;
    api.gameViewFile(archiveId, entry).then(
      (view) => live && setFile(view),
      (e: unknown) => {
        if (!live) return;
        setFile({ why: errorMessage(e) });
        const again = askAgainIn(e);
        if (again !== null) timer = setTimeout(() => setAsk((n) => n + 1), again);
      },
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [archiveId, entry, wanted, ask]);
  return file;
}

export function GameViewSwitch({ game, why, onGame }: { game: boolean; why: string | null; onGame: (on: boolean) => void }) {
  return (
    <>
      <div role="group" aria-label="Draw the map with" className="studio-hud flex shrink-0 gap-0.5 rounded-sm p-0.5">
        {(["Studio", "Game"] as const).map((m) => {
          const now = (m === "Game") === game;
          return (
            <WithReason key={m} reason={m === "Game" ? why : null}>
              <button type="button" aria-pressed={now} disabled={m === "Game" && why !== null} onClick={() => onGame(m === "Game")} className={cx("h-7 rounded-xs px-3 text-xs font-medium disabled:cursor-not-allowed disabled:text-text-3", now ? "bg-gold text-gold-ink" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}>
                {m}
              </button>
            </WithReason>
          );
        })}
      </div>
      {why !== null && <p role="note" className="min-w-0 max-w-md text-2xs text-text-2" data-selectable>{why}</p>}
    </>
  );
}
