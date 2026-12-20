// The game view in the 3D box. Game on starts the view tool on the box's map, at the place the
// studio's camera looks at; once its picture is there the page is clear over the box (index.css, `game-view`), so
// the picture shows from behind the page with the studio's overlays drawn over it. The studio's camera, the game's look
// (the bar) and the box's place in device pixels follow it there. The pointer names the placement under it (`pick`, at
// most 10 a second) and outlines it; a click shows it in a read-only card. Game off hides the picture and lets the tool
// idle; the tool is stopped when the box goes. Keys are the service's business. Also the
// old-client map page's, whose start names its world file (`file`), from which the backend takes the client and the map.
// And its tab's edit list (`edits`), drawn by a tool that draws edits: carried by the start, then sent to
// that start's tool once settled (`editsAfter`), which opens the map again with them while the studio's picture shows.

import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { api, errorMessage, events, type GameViewEdits, type GameViewFile, type GameViewHit, type GameViewLook, type GameViewRect, type GameViewReload } from "../../lib/api";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { pickNoted } from "./actors";
import { DEFAULT_LOOK, OUTLINE_REST, deviceRect, editsAfter, follow, heard, newest, notSaved, outlineOf, picturePixel, queuedGoes, reloadHeard, startPoint, throttle, toGameCamera, withReload, type EditsRefused, type Seen } from "./gameView";

type V3 = { x: number; y: number; z: number };
type Camera = NonNullable<ReturnType<typeof toGameCamera>>;
type Pointer = { clientX: number; clientY: number };
/** A pick at a pixel of the picture, for the pointer or the click counted `at`; a click's with the edits drawn then. */
type Pick = { x: number; y: number; at: number; drawn?: string | null };

/** Hover names: at most 10 picks a second, the newest point winning. */
const PICK_EVERY = 100;
/** The hovered placement's box: white and thin, fitted to the model, so it is seen and hides nothing. */
const OUTLINE = "#ffffff";
const OUTLINE_OPACITY = 1;

/** The page's own count of starts: each start's revision, so its events are told from those of a start before it. */
let starts = 0;
/** The newest start answered, of any page: the running tool's, so only its page sends it edits. */
let toolStart = 0;
/** Starts and stops go one after another: a box that goes and comes back at once does not race its own tool. */
let order: Promise<unknown> = Promise.resolve();
function inOrder<T>(f: () => Promise<T>): Promise<T> {
  const run = order.then(f);
  order = run.catch(() => undefined);
  return run;
}

const SIDES = ["left", "top", "right", "bottom"] as const;
/** The hole in the page (index.css), in CSS pixels on the box's whole device pixels, so its edges are the picture's. */
function hole(rect: GameViewRect, dpr: number) {
  const at = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
  SIDES.forEach((side, i) => document.documentElement.style.setProperty(`--game-hole-${side}`, `${at[i]! / dpr}px`));
}

export type GameView = ReturnType<typeof useGameView>;

/** The 3D box's scene, in three.js's space (the game's z turned), and its camera: the hover outline is added to `scene`,
 *  `draw` draws a picture soon after. MapStage's (servermap) and the old-client page's 3D view (TerrainViewport). */
export interface GameStage {
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  /** The camera the picture is drawn with, where that can be another than `camera` (MapStage's orthographic views):
   *  rays and points on the screen are counted with it. */
  eye?: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  draw: () => void;
}

/** `look`: "game" once the tool's picture of this start is there. `drawn`: the stage calls it after each picture, with the
 *  camera. `again`: [Start again]. `picture`, `setPicture`: the game's look (the bar). `hit`: the placement the pointer is
 *  on (`pointAt`); `card`: the one clicked (`choose`), and `cardDrawn` the edits its picture drew (JSON; null: not known). `save`: [Save picture]. `box` is the 3D box, `stage` its scene.
 *  `file`: the old-client page's world file, whose own client and map the start opens. `edits`: its tab's
 *  edit list as the game is sent it; `draws`: the start's tool draws them (null: not answered); `refused`:
 *  why the game shows none, or not the last. */
export function useGameView(game: boolean, number: number, box: RefObject<HTMLDivElement | null>, stage: RefObject<GameStage | null>, side: number, file?: GameViewFile, edits?: GameViewEdits) {
  const toast = useApp((s) => s.toast);
  const [seen, setSeen] = useState<Seen | null>(null);
  const [draws, setDraws] = useState<boolean | null>(null);
  const [refused, setRefused] = useState<EditsRefused | null>(null);
  // A reload of the map with the page's edits, from its `updating` to its first frame: the studio's picture shows.
  const [updating, setUpdating] = useState(false);
  const showing = withReload(seen, updating);
  const look = game && showing?.state === "ready" ? "game" : "studio";
  // Kept while the studio runs (Table and back, another map), not across a restart.
  const [chosen, setChosen] = useKept<GameViewLook | null>("server-maps:game-look", null);
  const picture = chosen ?? DEFAULT_LOOK;
  const [hit, setHit] = useState<GameViewHit | null>(null);
  // The pointer rested on the picture for OUTLINE_REST: only then is the hit outlined.
  const [rested, setRested] = useState(false);
  const rest = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const [card, setCard] = useState<GameViewHit | null>(null);
  const [cardDrawn, setCardDrawn] = useState<string | null>(null);
  // Why the click picked no monster or NPC (the tool's words); the start whose tool answered (its actors' lists).
  const [note, setNote] = useState<string | null>(null);
  const [started, setStarted] = useState<number | null>(null);
  /** Shared by the effects and the calls: Game on; the start last made, its map and, once it answered, its revision (place,
   *  camera and look go only to that tool); the camera last drawn; what was sent last; the box is gone; the look chosen; the
   *  picture is shown; the pointer's and the click's counts, so a late pick of an older one is not shown; the box waits for
   *  the camera and the look (`catchUp`). The file and its edits; whether the start's tool draws them; the
   *  edits it was sent last (JSON); the revision of the page's last reload sent; the edits the last start or reload sent carry,
   *  and those the picture shown draws: the same from its first frame, null before it. */
  const now = useRef({ game, latest: 0, map: null as number | null, tool: null as number | null, camera: null as Camera | null, rect: "", eye: "", dressed: "", gone: false, look: picture, shown: false, hovered: 0, clicked: 0, holding: false, side, file, edits, draws: null as boolean | null, sent: "", reload: null as number | null, loading: "", drawn: null as string | null });
  Object.assign(now.current, { game, side, look: picture, shown: look === "game", file, edits });
  const seenNow = useRef(seen);
  seenNow.current = seen;
  const listening = useRef<Promise<unknown>>(Promise.resolve());

  // Fired and not awaited: each waits for the service, which can wait for an `open` up to 30 s, and only the newest
  // rect, camera, look and pick go once the call before returns.
  const [send] = useState(() => {
    const n = now.current;
    const failed = (revision: number) => (e: unknown) => setSeen((s) => (s?.revision === revision ? heard(s, { state: "stopped", reason: errorMessage(e) }) : s));
    return {
      backdrop: newest((on: boolean) => api.gameViewBackdrop(on).catch((e: unknown) => toast("error", `The game view: ${errorMessage(e)}`))),
      place: newest(({ revision, rect }: { revision: number; rect: GameViewRect }) => api.gameViewPlace(rect).catch(failed(revision))),
      camera: newest(({ revision, eye, target }: Camera & { revision: number }) => api.gameViewCamera(eye, target).catch(failed(revision))),
      // A refused look leaves the tool running: said, not taken for a stop.
      look: newest((look: GameViewLook) => api.gameViewLook(look).catch((e: unknown) => toast("error", `The game's look: ${errorMessage(e)}`))),
      // Names on hover are a help only: a pick that fails names nothing, and a tool that stopped says so itself (`stopped`).
      hover: throttle(PICK_EVERY, newest(({ x, y, at }: Pick) => api.gameViewPick(x, y).then((h) => void (at === n.hovered && setHit(h)), () => undefined))),
      card: newest(({ x, y, at, drawn = null }: Pick) => pickNoted(x, y).then((p) => void (at === n.clicked && (setCard(p.hit), setCardDrawn(drawn !== null && drawn === n.drawn ? drawn : null), setNote(p.note ?? null))), (e: unknown) => toast("error", `The game view: ${errorMessage(e)}`))),
      // The page's edits to its start's tool, said if refused; a newer reload or start says its own.
      edits: newest((reload: GameViewReload) => {
        if (!queuedGoes(n, reload.start)) {
          if (!n.game) n.sent = ""; // Game on again sends them
          return Promise.resolve();
        }
        n.reload = reload.revision;
        Object.assign(n, { loading: JSON.stringify(reload.edits), drawn: null });
        const mine = () => n.tool === reload.start && n.reload === reload.revision;
        return api.gameViewEdits(reload).then(
          () => void (mine() && setRefused(null)),
          (e: unknown) => {
            if (!mine()) return;
            n.reload = null; // a late `updating` of it shows nothing
            setUpdating(false);
            setRefused({ at: "reload", words: errorMessage(e) });
          },
        );
      }),
    };
  });

  /** The box's place to the tool when it changed (after every start, resize, move and DPI change); the hole follows it. */
  const place = useCallback(() => {
    const n = now.current, el = box.current;
    if (!n.game || n.tool === null || n.holding || !el) return;
    const dpr = devicePixelRatio, rect = deviceRect(el.getBoundingClientRect(), dpr), key = JSON.stringify(rect);
    hole(rect ?? { x: 0, y: 0, width: 0, height: 0 }, dpr); // no box, no hole
    if (rect && key !== n.rect) void send.place({ revision: n.tool, rect });
    n.rect = key;
  }, [box, send]);
  /** The camera to the tool when it moved; answered when it is there. */
  const aim = useCallback(() => {
    const n = now.current, key = JSON.stringify(n.camera);
    if (!n.game || n.tool === null || !n.camera || key === n.eye) return Promise.resolve();
    n.eye = key;
    return send.camera({ revision: n.tool, ...n.camera });
  }, [send]);
  /** The game's look to the tool when it changed; answered when it is there. */
  const dress = useCallback(() => {
    const n = now.current, key = JSON.stringify(n.look);
    if (!n.game || n.tool === null || key === n.dressed) return Promise.resolve();
    n.dressed = key;
    return send.look(n.look);
  }, [send]);
  /** The studio's camera now, also before its first picture; one not at a finite place leaves the last. */
  const where = useCallback(() => {
    const n = now.current, camera = stage.current?.camera;
    if (camera) n.camera = toGameCamera(camera.position, camera.getWorldDirection(new THREE.Vector3())) ?? n.camera;
    return n.camera;
  }, [stage]);
  /** The page's edits to its start's tool once settled, opened again where a start would open. */
  const [push] = useState(() => {
    const n = now.current;
    const state = () => ({ game: n.game, tool: n.tool, newest: toolStart, draws: n.draws, framed: seenNow.current?.state === "ready", edits: n.edits, sent: n.sent });
    return editsAfter(state, (edits) => {
      const camera = where(), [x, z] = camera ? startPoint(camera, n.side) : [0, 0];
      if (n.tool === null || n.map === null || !n.file) return;
      n.sent = JSON.stringify(edits);
      void send.edits({ start: n.tool, revision: ++starts, map: n.map, x, z, file: n.file, edits });
    });
  });
  /** All of them to the tool again, in `follow`'s order: the box (and the hole) waits meanwhile. `show`: Game on again, the
   *  picture shown once the camera is there. */
  const catchUp = useCallback((show: boolean) => {
    const n = now.current;
    where();
    Object.assign(n, { rect: "", eye: "", dressed: "", holding: true });
    const placed = () => {
      n.holding = false;
      place();
    };
    void follow({ camera: aim, look: dress, show: () => void (show && n.game && send.backdrop(true)), place: placed });
  }, [where, aim, dress, place, send]);
  const drawn = useCallback((position: V3, direction: V3) => {
    now.current.camera = toGameCamera(position, direction) ?? now.current.camera;
    void aim();
  }, [aim]);

  const start = useCallback(() => {
    const n = now.current, revision = ++starts;
    Object.assign(n, { latest: revision, map: number, tool: null, draws: null, reload: null, drawn: null });
    setSeen({ revision, answered: false, state: "starting", reason: null });
    setDraws(null);
    setStarted(null);
    setRefused(null);
    setUpdating(false);
    void inOrder(async () => {
      await listening.current; // the events are heard before the tool can say anything
      if (n.gone) return null; // a box gone meanwhile starts none
      const camera = where(), [x, z] = camera ? startPoint(camera, n.side) : [0, 0];
      // where the studio's camera looks at the ground, inside the map; with the page's edits
      n.loading = JSON.stringify(n.edits ?? null);
      n.sent = JSON.stringify(n.edits ?? null);
      return api.gameViewStart(number, revision, x, z, file, n.edits);
    }).then(
      (info) => {
        if (!info || n.latest !== revision) return;
        setSeen((s) => (s?.revision === revision ? { ...s, answered: true } : s));
        Object.assign(n, { tool: revision, draws: info.drawsEdits });
        toolStart = revision;
        setDraws(info.drawsEdits);
        setStarted(revision);
        setRefused(info.editsRefused === null ? null : { at: "start", words: info.editsRefused });
        catchUp(false); // the box last: no picture, so no `ready`, before it
        push(); // Edits changed since the start was sent go once settled
      },
      (e: unknown) => setSeen((s) => (s?.revision === revision ? { ...s, answered: true, state: "stopped", reason: errorMessage(e) } : s)),
    );
  }, [number, where, catchUp, file, push]);

  /** The pixel of the picture a pointer is on, while it is shown. */
  const pixelAt = useCallback((at: Pointer) => {
    const el = box.current, dpr = devicePixelRatio, rect = now.current.shown && el ? deviceRect(el.getBoundingClientRect(), dpr) : null;
    return rect && picturePixel(rect, at.clientX, at.clientY, dpr);
  }, [box]);
  /** The pointer over the picture; null: gone, held, or on a studio thing that names itself (`gameHovers`). Each move
   *  hides the outline until the pointer rests again. */
  const pointAt = useCallback((at: Pointer | null) => {
    const n = now.current, pixel = at && pixelAt(at);
    clearTimeout(rest.current);
    setRested(false);
    if (pixel) {
      rest.current = setTimeout(() => setRested(true), OUTLINE_REST);
      return send.hover({ ...pixel, at: n.hovered });
    }
    n.hovered++;
    setHit(null);
  }, [pixelAt, send]);
  /** A click on the picture: the placement under it in the card, or none. */
  const choose = useCallback((at: Pointer) => {
    const n = now.current, pixel = pixelAt(at);
    n.clicked++;
    setNote(null);
    if (pixel) void send.card({ ...pixel, at: n.clicked, drawn: n.drawn });
    else setCard(null);
  }, [pixelAt, send]);
  const save = useCallback(() => {
    void (async () => {
      let path: string | null = null;
      try {
        path = await api.saveFile("Save the game's picture", `map ${number}.png`, ["png"], "PNG picture");
        if (!path) return; // cancelled: nothing is sent
        await api.gameViewSave(path); // the tool writes there and nowhere else
        toast("ok", `The picture is saved: ${path}`);
      } catch (e) {
        toast("error", notSaved(path, errorMessage(e)));
      }
    })();
  }, [number, toast]);

  useEffect(() => {
    const un = events.onGameViewState((e) => {
      setSeen((s) => (s ? heard(s, e) : s));
      const reload = now.current.reload;
      setUpdating((u) => reloadHeard(u, reload, e));
      if (e.state === "ready" && (e.revision === now.current.latest || e.revision === reload)) now.current.drawn = now.current.loading;
      // The start's first frame lets the page's edits go.
      if (e.state === "ready" && e.revision === now.current.latest) push();
    });
    listening.current = un.catch(() => undefined);
    return () => void un.then((off) => off(), () => undefined);
  }, [push]);
  useEffect(() => {
    const n = now.current;
    n.gone = false;
    return () => {
      Object.assign(n, { gone: true, tool: null });
      if (n.map !== null) void inOrder(() => api.gameViewStop()).catch((e: unknown) => toast("error", `The view tool: ${errorMessage(e)}`));
      n.map = null;
    };
  }, [toast]);

  useEffect(() => {
    if (!game) return;
    const n = now.current, s = seenNow.current;
    if (n.map !== number || !s || s.state === "stopped") {
      void send.backdrop(true);
      start();
    } else catchUp(true); // the idle tool, shown again: the box, the camera and the look may have changed meanwhile
    push(); // Edits made while Game was off
    const size = new ResizeObserver(place);
    if (box.current) size.observe(box.current, { box: "device-pixel-content-box" }); // also a sharper screen
    addEventListener("resize", place);
    return () => {
      size.disconnect();
      removeEventListener("resize", place);
      void send.backdrop(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game, number]);
  useEffect(() => void dress(), [picture, dress]);
  // Each change of the tab's edits (a finished move or turn, Undo, an Edit-view edit) goes once settled.
  useEffect(() => push(), [edits, push]);

  useEffect(() => {
    if (look !== "game") return;
    const html = document.documentElement, n = now.current;
    place();
    html.classList.add("game-view");
    return () => {
      html.classList.remove("game-view");
      for (const side of SIDES) html.style.removeProperty(`--game-hole-${side}`);
      n.hovered++; // a pick on its way names nothing now
      n.clicked++;
      setHit(null);
      setCard(null);
      setNote(null);
    };
  }, [look, place]);

  useEffect(() => () => clearTimeout(rest.current), []);
  // The placement the pointer rests on, outlined over the picture: its own box as placed (`outlineOf`), all of it.
  const lines = outlineOf(hit, rested);
  const outlineKey = lines && lines.join();
  useEffect(() => {
    const s = stage.current, ends = outlineKey && lines;
    if (!s || !ends) return;
    const shape = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(ends, 3));
    const ink = new THREE.LineBasicMaterial({ color: OUTLINE, transparent: true, opacity: OUTLINE_OPACITY, depthTest: false });
    const outline = new THREE.LineSegments(shape, ink);
    outline.raycast = () => {}; // never in the way of a pick
    outline.renderOrder = 10;
    s.scene.add(outline);
    s.draw();
    return () => {
      s.scene.remove(outline);
      shape.dispose();
      ink.dispose();
      s.draw();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [outlineKey, stage]);

  /** Where the studio's camera looks at the ground (x, z), the place the nearest monsters and NPCs are chosen around. */
  const aimAt = useCallback(() => {
    const camera = where();
    return camera ? startPoint(camera, now.current.side) : null;
  }, [where]);
  return { look, seen: game ? showing : null, counters: game ? (seen?.counters ?? null) : null, draws: game ? draws : null, refused: game ? refused : null, again: start, drawn, picture, setPicture: setChosen, hit, pointAt, card, cardDrawn, closeCard: () => (setCard(null), setNote(null)), note, choose, save, started, aimAt } as const;
}
