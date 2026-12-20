// An old client's map in 3D with [Studio | Game]: the page's own 3D view (Map3DView), and with Game the
// game's own Direct3D 11 picture of the map under it, drawn by the view tool Settings names from the client the file was
// opened from: map n of `world\<n>.wld` (game_view_file, src/features/gameview). Loaded with the
// 3D view, on first use (LegacyMap). It says what the game does not draw yet, and is shown with the
// studio's own words, framing the field, for a map the studio cannot read.
// A click selects a place, and the handles move and turn it, and move and size its boxes (useMove3D `boxes`).
// The game draws the tab's edits, with a tool that draws them; the page says what it does not draw, and why.
// Its own switches say which lists are marked, apart for Studio's picture and the game's, which has none at first; a click
// on a placement of the game's picture selects it (shown3d).

import { lazy, Suspense, useEffect, useMemo, useRef, useState, type ComponentProps, type MouseEvent, type PointerEvent } from "react";
import { ChevronDown, ChevronRight, Redo2, Undo2 } from "lucide-react";
import { formatCount } from "../../lib/format";
import { NO_DRAFT, type MapDraft } from "../../lib/legacy/mapEditApi";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { Map3DView } from "../world/map3d";
import { editsNote, fieldBounds, fileBlocked, fileNote, gameEdits, gameHovers, hoverLabel, NOT_SHOWN, still, type GameFileAnswer } from "../gameview/gameView";
import { GameViewBar } from "../gameview/GameViewBar";
import { GameViewSwitch, useNoGameView } from "../gameview/GameViewSwitch";
import { FlyHint, GameViewWords } from "../gameview/GameViewWords";
import { MapSwitch } from "../gameview/MapSwitch";
import { PlacementCard } from "../gameview/PlacementCard";
import { useGameView, type GameStage } from "../gameview/useGameView";
import { useActorSource, useActorsSwitch, useGameActors } from "../gameview/useGameActors";
import { ACTOR_LIST, OPEN_SERVER_MAP } from "../gameview/actorPick";
import type { MapSel, WorldDoc } from "../world/mapModel";
import { placedBy, shownIn } from "./shown3d";
import { fieldHeight, type Floor } from "./move3d";
import { useMove3D } from "./useMove3D";
import { shown } from "../../lib/keyBindings";

const TerrainPanel = lazy(() => import("../servermap/terrain/TerrainPanel"));
const PlacePanel = lazy(() => import("../servermap/library/PlacePanel"));

/** What the studio says of its own reading of a file it cannot draw (LegacyMap's words). */
export interface Unread {
  title: string;
  message: string | null;
}

type Props = Omit<ComponentProps<typeof Map3DView>, "game" | "visible"> & {
  archiveId: number;
  entry: number;
  /** The map's size, which the game's picture starts inside. */
  side: number;
  /** The file as the game view takes it (`useGameFile`). */
  file: GameFileAnswer;
  /** The studio's words when it cannot read the file itself (then `doc` is empty). */
  unread?: Unread;
  /** The tab whose edit list the moves go to, whether the page edits the file, and the file's SHA-256 as read. */
  tabKey?: string;
  editable: boolean;
  read: string;
  /** The file as read; `doc` is it with the tab's moves drawn over it. */
  asRead: WorldDoc;
  onSelect: (s: MapSel | null) => void;
};

export default function LegacyMap3D({ archiveId, entry, side, file, unread, tabKey, editable, read, asRead, onSelect, ...view }: Props) {
  const map = file && "map" in file ? file.map : null;
  // Not remembered, so a map opens as the studio view (as MapTab).
  const [chosen, setChosen] = useState(true); // the textured picture first; Studio is a click away
  const why = fileBlocked(file, useNoGameView(map !== null)), game = chosen && why === null && map !== null;
  const box = useRef<HTMLDivElement>(null), stage = useRef<GameStage | null>(null);
  // The tab's edit list (the moves here, Undo, the Edit view's edits), drawn by the game as Save would stage it.
  const draft = useApp((s) => (tabKey ? (s.drafts[tabKey] as MapDraft | undefined) : undefined)) ?? NO_DRAFT;
  const edits = useMemo(() => gameEdits(draft, read), [draft, read]);
  const gv = useGameView(game, map ?? 0, box, stage, side, { archiveId, entry }, edits);
  // The monsters and NPCs of the map's server half, never selected here: they are edited on its own page.
  const switched = useActorsSwitch(), src = useActorSource(archiveId, entry, game && switched[0]);
  const ga = useGameActors(gv, switched, src.rows, src.revision, false, src.names);
  // The marks switched by hand, of each picture; a reload shows Studio's for a moment, with the game's marks.
  const [studioKept, keepStudio] = useKept<Record<string, boolean>>("legacy-map:shown", {});
  const [gameKept, keepGame] = useKept<Record<string, boolean>>("legacy-map:shown-game", {});
  const [open, setOpen] = useKept("legacy-map:shown-open", true);
  const inGame = gv.look === "game" || (gv.started !== null && gv.seen?.state === "updating");
  const visible = useMemo(() => (inGame ? shownIn("game", view.layers, gameKept) : shownIn("studio", view.layers, studioKept)), [inGame, view.layers, gameKept, studioKept]);
  const listed = view.layers.filter((l) => l.total > 0);
  // Room for the switches at the top right, so they cover nothing the page says.
  const beside = !listed.length ? "right-3" : open ? "right-64" : "right-44";
  // End puts a place on the field's ground; a dungeon has no grid to stand on here.
  const terrain = view.terrain;
  const floor = useMemo<Floor | undefined>(() => (terrain ? (x, z) => fieldHeight(terrain, x, z) : undefined), [terrain]);
  const mv = useMove3D({ archiveId, entry, tabKey, editable, read, file: asRead, doc: view.doc, layers: view.layers, visible, selection: view.selection, onSelect, stage, floor, boxes: true });
  const note = fileNote(file, gv.draws);
  const said = editsNote(gv.draws, edits.ops.length, gv.refused);

  // A click on the game's picture with no mark under it: the placement it shows there is selected, once the tool names it.
  const free = useRef(false);
  const [chosenSays, setChosenSays] = useState<string | null>(null);
  useEffect(() => {
    const to = gv.card && free.current ? placedBy(gv.card, { drawn: gv.refused ? null : gv.cardDrawn, draft, read, doc: asRead }) : null;
    setChosenSays(typeof to === "string" ? to : null);
    if (to && typeof to !== "string") (onSelect(to), gv.closeCard()); // the page's Properties say what it is
    // Once for each answer: later edits say nothing of it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gv.card]);

  // The pointer over the game's picture names the placement under it; a click that did not turn the camera shows it.
  const [hover, setHover] = useState<{ x: number; y: number; right: boolean } | null>(null);
  const down = useRef({ x: 0, y: 0 });
  const leave = () => (setHover(null), gv.pointAt(null));
  const named = hover && hoverLabel(gv.hit, ga.known(gv.hit));
  const { moving, ...keys } = mv.pointer;
  const pointer = {
    ...keys,
    className: cx("outline-none focus-visible:ring-1 focus-visible:ring-gold/60 focus-visible:ring-inset", moving ? "cursor-move" : named && "cursor-pointer"),
    onPointerDown: (x: PointerEvent<HTMLDivElement>) => {
      down.current = { x: x.clientX, y: x.clientY };
      // The keys move the selected place: the picture takes them (its tools keep their own focus). While the right button
      // looks they are the canvas's, to fly.
      if (x.button === 0 && x.target instanceof HTMLCanvasElement) x.currentTarget.focus({ preventScroll: true });
      leave();
    },
    // A press leaves the focus on the canvas; once it ends, the box has it, whose name says the keys.
    onLostPointerCapture: (x: PointerEvent<HTMLDivElement>) => {
      if (x.target instanceof HTMLCanvasElement && x.target === document.activeElement) x.currentTarget.focus({ preventScroll: true });
    },
    onPointerMove: (x: PointerEvent<HTMLDivElement>) => {
      mv.hover(x);
      if (x.buttons || gv.look !== "game" || !(x.target instanceof HTMLCanvasElement)) return leave();
      const at = x.currentTarget.getBoundingClientRect();
      setHover({ x: x.clientX - at.left, y: x.clientY - at.top, right: x.clientX > at.left + at.width / 2 });
      gv.pointAt(gameHovers({ buttons: x.buttons, gesture: moving, studio: mv.under(x) }) ? x : null); // a place shown is the page's
    },
    onPointerLeave: leave,
    onClick: (x: MouseEvent<HTMLDivElement>) => {
      if (x.buttons) return; // the right button still looks around
      // A double-click fits the view. The boxes of the kinds switched on are picked too, after the marks, to move and size.
      if (x.detail <= 1) free.current = mv.pick(x, down.current, true);
      if (gv.look === "game" && x.detail <= 1 && x.target instanceof HTMLCanvasElement && still(down.current, x)) gv.choose(x);
    },
  };
  const over = (
    <>
      <div className={cx("pointer-events-none absolute top-3 left-3 flex flex-col items-start gap-2 *:pointer-events-auto", beside)}>
        {unread && (
          <p role="status" className="studio-hud max-w-xl rounded-sm px-3 py-1.5 text-xs text-text-1" data-selectable>
            {unread.title}
            {unread.message ? `: ${unread.message.replace(/\.$/, "")}` : ""}. The game's own picture of the map can still be shown: press Game.
          </p>
        )}
        {game && <GameViewBar look={gv.picture} onLook={gv.setPicture} onSave={gv.save} saveWhy={gv.look === "game" ? null : NOT_SHOWN} actors={{ ...ga, words: [...src.words, ...ga.words] }} />}
        {note && <p role="note" className="studio-hud max-w-xl rounded-sm px-3 py-1.5 text-xs text-text-1">{note}</p>}
        {said && <p role="note" className="studio-hud max-w-xl rounded-sm px-3 py-1.5 text-xs text-text-1">{said}</p>}
        {gv.card && <PlacementCard hit={gv.card} onClose={gv.closeCard} at={ga.known(gv.card)} words={gv.card.list === ACTOR_LIST ? `${OPEN_SERVER_MAP}.` : chosenSays} />}
        {gv.note && <p role="note" className="studio-hud max-w-xl rounded-sm px-3 py-1.5 text-xs text-text-1">{gv.note}</p>}
        {editable && tabKey && terrain && (
          <Suspense fallback={null}>
            <TerrainPanel
              terrain={terrain} handle={stage} canvas={() => box.current?.querySelector("canvas")} archiveId={archiveId} entry={entry} read={read} draft={draft} edit={mv.edit} deselect={() => onSelect(null)}
              doc={asRead} lists={[]} undo={() => void mv.undo()} edits={mv.edits} back={mv.back} redo={mv.redo} redos={mv.redos}
            />
          </Suspense>
        )}
        {editable && tabKey && (
          <Suspense fallback={null}>
            <PlacePanel
              archiveId={archiveId} entry={entry} handle={stage} canvas={() => box.current?.querySelector("canvas")} floor={floor ?? null} doc={view.doc} read={read} edit={mv.edit}
              select={onSelect} say={(words) => useApp.getState().toast("warn", words)}
            />
          </Suspense>
        )}
      </div>
      {listed.length > 0 && (
        <div className={cx("studio-hud absolute top-3 right-3 flex max-h-[calc(100%-8rem)] flex-col rounded-md p-1.5", open && "w-60")} role="group" aria-label="Shown in the map">
          <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-8 shrink-0 items-center gap-2 rounded-sm px-2 text-xs font-medium text-text-1 hover:bg-bg-3 aria-expanded:text-gold">
            {open ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />} Shown in the map
            {open && <span className="ml-auto font-mono text-2xs text-text-2 tabular">{listed.filter((l) => visible[l.id]).length}/{listed.length}</span>}
          </button>
          {open && (
            <div className="mt-1 flex min-h-0 flex-col overflow-y-auto border-t border-line pt-1 *:shrink-0">
              {listed.map((l) => (
                <MapSwitch key={l.id} on={visible[l.id]!} name={l.label} colour={l.color} more={formatCount(l.total)} title={visible[l.id] ? "Hide them" : "Show them"} turn={() => (inGame ? keepGame : keepStudio)((now) => ({ ...now, [l.id]: !visible[l.id] }))} />
              ))}
            </div>
          )}
        </div>
      )}
      <div className={cx("pointer-events-none absolute bottom-3 left-3 flex flex-col items-start gap-2", beside)}>
        <GameViewWords view={gv} onStudio={() => setChosen(false)} />
        <FlyHint />
      </div>
      {hover && named && (
        <p className="pointer-events-none absolute z-10 max-w-[70%] truncate rounded-md border border-line bg-bg-0/95 px-2 py-1 text-xs text-text-0" style={{ left: hover.x, top: hover.y, transform: `translate(${hover.right ? "calc(-100% - 12px)" : "14px"}, 14px)` }}>
          {named}
        </p>
      )}
    </>
  );
  // The tab's edits, as the Edit view counts them, and why the selected place has no handles.
  const tools = (
    <>
      <GameViewSwitch game={game} why={why} onGame={setChosen} />
      {editable && tabKey && (
        <>
          <Button icon={Undo2} disabled={(!mv.edits && !mv.back) || mv.busy} onClick={() => void mv.undo()} title={mv.edits || !mv.back ? `Takes the last edit back (${shown("undo")})` : `Steps back over the last save, then takes its last edit back (${shown("undo")}): the change list holds the map as it was before that save, and its edits are here again, not saved`}>
            Undo
          </Button>
          {mv.redos > 0 && <Button icon={Redo2} disabled={mv.busy} onClick={() => void mv.redo()} title={`Makes the edit Undo took back again (${shown("redo")})`}>Redo</Button>}
          <span className="text-2xs text-text-2" role="status">
            {mv.edits ? `${formatCount(mv.edits)} edit${mv.edits === 1 ? "" : "s"}, not saved: Save is in the Edit view` : "No edits"}
          </span>
        </>
      )}
      {mv.why && (
        <span className="min-w-0 max-w-[28rem] truncate text-2xs text-text-2" title={mv.why} role="note">
          {mv.why}
        </span>
      )}
    </>
  );
  return (
    <Map3DView
      {...view}
      doc={mv.doc}
      visible={visible}
      client={{ archiveId, entry }}
      game={{ tools, over, box, stage, mode: gv.look, onDrawn: (p, d) => (gv.drawn(p, d), mv.follow(p)), pointer, field: fieldBounds(side) }}
    />
  );
}
