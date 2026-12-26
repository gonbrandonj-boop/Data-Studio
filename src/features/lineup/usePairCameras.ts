// The two cameras of a page with two models side by side ("Compare models", "Compare values"). Each stage's view is
// read and given through its handle; nothing of it is React state but what is said of it (the zoom, and the turn while
// a model is turned). Linked, a view the user moved on one stage is given to the other; at the same scale each stage
// draws at its share of the larger model's fit. Reads and moves cameras: no table is touched.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import type { ViewportHandle } from "../../components/ModelViewport";
import { drawnAt, readout, sameView, scalesOf, shared, zoomStepped, type PairView } from "./pairRules.ts";

export type At = 0 | 1;
export const other = (i: At): At => (i === 0 ? 1 : 0);
/** A turn of the arrows, and of the arrows with Shift, in radians (the reference's 5° and 15°). */
const STEP = (5 * Math.PI) / 180, STEP_FAR = (15 * Math.PI) / 180;
export interface Said { yaw: number; pitch: number; zoom: number }

/** `box`: the page, in which stage `i`'s picture is under `[data-pair-scene="i"]`. `sideKey`: what names the row a
 *  side shows now (a view kept for a swapped row is taken by that row's model alone). */
export function usePairCameras(box: RefObject<HTMLElement | null>, a: { linked: boolean; same: boolean; active: At; sideKey: (i: At) => string }) {
  const eyeA = useRef<ViewportHandle | null>(null), eyeB = useRef<ViewportHandle | null>(null);
  const eyes = [eyeA, eyeB] as const;
  const linkedNow = useRef(a.linked), sameNow = useRef(a.same), activeNow = useRef(a.active), keyNow = useRef(a.sideKey);
  linkedNow.current = a.linked;
  sameNow.current = a.same;
  activeNow.current = a.active;
  keyNow.current = a.sideKey;
  /** `scale`: how much of its own fit each stage draws at. `last`: the view each stage was seen at or given last.
   *  `want`: the view a side takes when the model of the row named arrives (a swap). */
  const cam = useRef<{ scale: [number, number]; last: [PairView | null, PairView | null]; want: [{ view: PairView; of: string } | null, { view: PairView; of: string } | null] }>({ scale: [1, 1], last: [null, null], want: [null, null] });
  const [said, setSaid] = useState<[Said | null, Said | null]>([null, null]);
  const tell = useCallback((i: At, real: PairView) => {
    const now = readout(shared(real, cam.current.scale[i]));
    setSaid((was) => (was[i] && was[i]!.yaw === now.yaw && was[i]!.pitch === now.pitch && was[i]!.zoom === now.zoom ? was : i === 0 ? [now, was[1]] : [was[0], now]));
  }, []);
  /** A stage given a view the two share. */
  const give = useCallback((i: At, view: PairView) => {
    const real = drawnAt(view, cam.current.scale[i]);
    cam.current.last[i] = real;
    eyes[i].current?.setPose(real);
    tell(i, real);
  }, [tell]); // eslint-disable-line react-hooks/exhaustive-deps
  const sharedOf = (i: At): PairView | null => { const p = eyes[i].current?.pose(); return p ? shared(p, cam.current.scale[i]) : null; };
  /** How large stage `i`'s model is to its picture: a fit fills the picture's height, and a stage with a bar over it
   *  ("Worn by") has a lower picture than the one beside it. */
  const reachOf = (i: At): number | null => {
    const reach = eyes[i].current?.pose()?.reach, high = box.current?.querySelector<HTMLElement>(`[data-pair-scene="${i}"] canvas`)?.clientHeight;
    return reach === undefined ? null : high ? reach / high : reach;
  };
  /** The stages' scales as they should be now, each keeping the view it shares. */
  const rescale = useCallback((to: boolean) => {
    const views = [sharedOf(0), sharedOf(1)];
    cam.current.scale = scalesOf([reachOf(0), reachOf(1)], to);
    views.forEach((v, i) => v && give(i as At, v));
  }, [give]); // eslint-disable-line react-hooks/exhaustive-deps
  /** After every picture of stage `i`: a view the user moved is said, and with the cameras linked the other takes it. */
  const drawn = useCallback((i: At) => {
    const p = eyes[i].current?.pose();
    if (!p || sameView(p, cam.current.last[i])) return;
    cam.current.last[i] = p;
    tell(i, p);
    if (linkedNow.current && eyes[other(i)].current?.pose()) give(other(i), shared(p, cam.current.scale[i]));
  }, [give, tell]); // eslint-disable-line react-hooks/exhaustive-deps
  /** Another model stands on stage `i`, fitted: it takes the view kept for it (a swap), else the other's where the
   *  cameras are linked, else the fit it has; and the scales are measured again. */
  const modelCame = useCallback((i: At) => {
    const mine = eyes[i].current?.pose();
    if (!mine) return;
    const c = cam.current, o = other(i);
    const theirs = sharedOf(o);
    const kept = c.want[i]?.of === keyNow.current(i) ? c.want[i]!.view : null;
    c.want[i] = null;
    c.scale = scalesOf([reachOf(0), reachOf(1)], sameNow.current);
    give(i, kept ?? (linkedNow.current ? theirs : null) ?? mine);
    if (theirs) give(o, theirs);
  }, [give]); // eslint-disable-line react-hooks/exhaustive-deps
  /** A stage as a fit shows it; with the cameras linked the other takes that view by its next picture. */
  const reset = (i: At) => {
    const eye = eyes[i].current;
    eye?.fit();
    const p = eye?.pose();
    if (p) (cam.current.last[i] = null, give(i, { ...p, zoom: 100 }), linkedNow.current && eyes[other(i)].current?.pose() && give(other(i), { ...p, zoom: 100 }));
  };
  // Linked, the two are one view: the fit of the side in use. Apart, each has its own.
  const resetBoth = () => (linkedNow.current && eyes[other(activeNow.current)].current?.pose() ? (eyes[other(activeNow.current)].current?.fit(), reset(activeNow.current)) : ([0, 1] as const).forEach((i) => { const eye = eyes[i].current; eye?.fit(); const p = eye?.pose(); if (p) give(i, { ...p, zoom: 100 }); }));
  /** The cameras made linked (or not): linked, the side in use is the view of both from now on. */
  const relink = (on: boolean) => {
    const v = on ? sharedOf(activeNow.current) : null;
    if (v) give(other(activeNow.current), v);
  };
  /** The two rows about to change sides (`keys`: their names as they are now): each view goes with its row. Given at
   *  once (two rows of one model bring no new model to a stage), and kept for the model that arrives. */
  const swapViews = (keys: readonly [string, string]) => {
    const views = [sharedOf(0), sharedOf(1)];
    cam.current.want = [views[1] ? { view: views[1], of: keys[1] } : null, views[0] ? { view: views[0], of: keys[0] } : null];
    if (views[1]) give(0, views[1]);
    if (views[0]) give(1, views[0]);
  };
  /** A side given another row by the user: no view is kept for the one before. */
  const forget = (i: At) => void (cam.current.want[i] = null);

  // The turn is said while the model is turned: with the pointer down on it, and for a moment after an arrow.
  const [turning, setTurning] = useState<At | null>(null);
  const calm = useRef(0);
  const turned = (i: At) => (setTurning(i), window.clearTimeout(calm.current), (calm.current = window.setTimeout(() => setTurning(null), 900)));
  useEffect(() => () => window.clearTimeout(calm.current), []);
  /** The pointer down on stage `i`, and up again. */
  const held = (i: At | null) => (window.clearTimeout(calm.current), setTurning(i));
  /** The keys of a model: the arrows turn it, minus and plus zoom, 0 puts the view back. */
  const onPaneKey = (e: KeyboardEvent<HTMLDivElement>, i: At) => {
    if (e.ctrlKey || e.altKey || e.metaKey || e.target !== e.currentTarget) return;
    const eye = eyes[i].current, by = e.shiftKey ? STEP_FAR : STEP;
    const turn = e.key === "ArrowLeft" ? [-by, 0] : e.key === "ArrowRight" ? [by, 0] : e.key === "ArrowUp" ? [0, by] : e.key === "ArrowDown" ? [0, -by] : null;
    if (turn) return void (e.preventDefault(), eye?.nudge(turn[0]!, turn[1]!), turned(i));
    if (e.key === "-" || e.key === "+" || e.key === "=") {
      const now = sharedOf(i);
      return void (e.preventDefault(), now && eye?.zoomTo(zoomStepped(now.zoom, e.key !== "-") * cam.current.scale[i]));
    }
    if (e.key === "0") return void (e.preventDefault(), reset(i));
  };
  return { eyeA, eyeB, said, drawn, modelCame, rescale, reset, resetBoth, relink, swapViews, forget, turning, held, onPaneKey };
}
