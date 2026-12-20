// "Measure the whole map" of Build > Performance (mapHeat.ts): the camera looks at each place of a grid in turn, the
// picture is drawn and timed there, and the camera comes back. What was measured lies over the ground while the window
// is open, and the slowest places are listed to fly to.
import { useEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import { Button } from "../../../components/ui/primitives";
import { drawSheet } from "../walls/overlay";
import { flyTo, groundOf, useDrawn, type ProofProps } from "../proof/shared";
import { CARD_FROM, HEAT_PICTURES, HEAT_SIDE, heatOf, heatPixels, heatText, LOOK_DOWN, middleFrom, PAGE_FROM, spotsOf, spotWords, type MapHeat as Heat, type Timed } from "./mapHeat";
import { useCopy } from "./useCopy";

/** A place is given up on after this many turns of the screen without its pictures: a stage that draws nothing (its
 *  graphics context lost) would never count them up. */
const TURNS = HEAT_PICTURES * 8;

export function WholeMap(p: ProofProps & { off: boolean; busy: (on: boolean) => void }) {
  const { handle, view, floor } = p;
  const [at, setAt] = useState<number | null>(null), [heat, setHeat] = useState<Heat | null>(null), [away, setAway] = useState(0), [why, setWhy] = useState("");
  const running = useRef(false), here = useRef(true), copy = useCopy();
  useEffect(() => {
    here.current = true;
    return () => void ((here.current = false), (running.current = false));
  }, []);
  // Another map's places are not this one's.
  useEffect(() => setHeat(null), [view.size, p.map.tableId]);
  useDrawn(handle, useMemo(() => (floor && heat && at === null ? () => drawSheet(view.size, heat.side, heatPixels(heat), floor) : null), [floor, heat, at, view.size]));
  const [where, setWhere] = useState("This map");

  const run = async () => {
    const stage = handle.current;
    if (!stage || running.current) return;
    if (stage.mode !== "studio") return setWhy("The game's own picture is shown: switch to Studio to measure the studio's.");
    if (stage.lens.projection !== "perspective" || stage.lens.walk) return setWhy("Measured in the perspective view, not on foot: switch to it first.");
    setWhy("");
    const number = stage.meters()?.number ?? null;
    setWhere(number === null ? "This map" : `Map ${number}`);
    running.current = true;
    p.busy(true);
    setHeat(null);
    const camera = stage.camera, from = camera.position.clone(), turned = camera.rotation.clone();
    const spots = spotsOf(view.size), step = view.size / HEAT_SIDE, timed: Timed[] = [];
    /** It goes on while this window is open and not stopped, and the same stage still shows the same map's studio picture. */
    const going = () => running.current && handle.current === stage && stage.mode === "studio" && (stage.meters()?.number ?? null) === number;
    /** `HEAT_PICTURES` pictures from where the camera is: each one's time for the page, and the card's as it comes.
     *  `whole`: all of them were drawn. */
    const pictures = () =>
      new Promise<{ page: (number | null)[]; card: (number | null)[]; whole: boolean }>((done) => {
        const page: (number | null)[] = [], card: (number | null)[] = [];
        let seen = 0, last = stage.info.gpu, turns = 0;
        // After each picture: its own time is known once all that follows it has run, so it is read at the next one.
        const stop = stage.watch(() => {
          if (seen > 0) page.push(stage.info.cpu);
          const now = stage.info.gpu;
          card.push(now !== null && now !== last ? now : null);
          last = now;
          seen++;
        });
        const again = () => {
          if (seen > HEAT_PICTURES || !going() || ++turns > TURNS) return (stop(), done({ page, card, whole: seen > HEAT_PICTURES }));
          stage.draw();
          requestAnimationFrame(again);
        };
        again();
      });
    try {
      for (const [i, s] of spots.entries()) {
        if (!going()) break;
        setAt(i);
        const y = floor?.floor(s.x, s.z, Infinity) ?? groundOf(view);
        camera.rotation.set(-LOOK_DOWN, 0, 0);
        stage.goTo(s.x, y, s.z, step);
        if (i === 0) setAway(camera.position.distanceTo(new THREE.Vector3(s.x, y, -s.z)));
        const { page, card, whole } = await pictures(), mine = middleFrom(page, PAGE_FROM);
        // Stopped, gone or not drawn before all its pictures came: a place timed by fewer is not kept.
        if (!whole || mine === null) break;
        timed.push({ ...s, page: mine, card: middleFrom(card, CARD_FROM), calls: stage.info.calls, triangles: stage.info.triangles });
      }
    } finally {
      // The camera goes back whatever happened: the stage is kept for coming back to its tab, so it is put back there
      // too, and drawn only where it is still the one shown.
      camera.position.copy(from);
      camera.rotation.copy(turned);
      if (handle.current === stage) stage.draw();
      running.current = false;
      if (here.current) {
        // What was timed is said of the map it was timed on, where that is still shown.
        setHeat(timed.length && handle.current === stage && (stage.meters()?.number ?? null) === number ? heatOf(view.size, timed) : null);
        setAt(null);
        p.busy(false);
      }
    }
  };

  const all = HEAT_SIDE * HEAT_SIDE;
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={() => void run()} disabled={p.off || at !== null} title={`Looks at each of ${all} places of the map in turn from the same distance, draws ${HEAT_PICTURES} pictures there and times them. The camera comes back after. What a place took lies over the ground while this window is open`}>
          {at === null ? "Measure the whole map" : `Place ${at + 1} of ${all}`}
        </Button>
        {at !== null && <Button tone="ghost" onClick={() => void (running.current = false)} title="Stops now: the places timed in full so far are kept, and the camera comes back">Stop</Button>}
        {heat && at === null && <Button tone="ghost" onClick={() => copy(heatText(heat, where, away))} title="Copy what was measured as text">Copy</Button>}
        {heat && at === null && <Button tone="ghost" onClick={() => setHeat(null)} title="Takes what was measured off the ground">Clear</Button>}
      </div>
      {why && <p role="alert" className="text-2xs text-warn">{why}</p>}
      {heat && at === null && (
        <>
          <p role="status" aria-label="The whole map measured" className="text-2xs whitespace-pre-line">{heatText(heat, where, away).split("\n").slice(0, 3).join("\n")}</p>
          <ul aria-label="The slowest places" className="max-h-28 overflow-y-auto text-2xs">
            {heat.slowest.map((t) => (
              <li key={`${t.x},${t.z}`}>
                <button type="button" className="w-full rounded-sm px-1 text-left hover:bg-bg-3" title="Fly there" onClick={() => flyTo(p, t.x, t.z, heat.step)}>{spotWords(t)}</button>
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
