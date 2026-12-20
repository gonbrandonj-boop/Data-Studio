// Build > Performance: what the 3D picture counts of itself, read twice a second, a measurement of the view the
// camera has now, and one of the whole map place by place (WholeMap). Every number is counted or timed on this computer as the picture is drawn; where something is not
// measured (the graphics card's time in some browsers, the game's own picture) it says so and gives no number.
import { useEffect, useRef, useState } from "react";
import { formatBytes, formatCount } from "../../../lib/format";
import { useShared } from "../../workspace/shared";
import { Button } from "../../../components/ui/primitives";
import { useStageStats } from "../useStageStats";
import type { ProofProps } from "../proof/shared";
import { gameStats, useGameRate } from "./gameCounters";
import { heldBy, type Held } from "./held";
import { useCopy } from "./useCopy";
import { WholeMap } from "./WholeMap";
import { BUDGET, measuredOf, measuredText, TARGET, targetWords, type Measured } from "./measure";
import { GRASS_FAR_FIRST, GRASS_FAR_KEPT } from "./stageInfo";

/** How long a measurement draws, in milliseconds. */
const MEASURE_MS = 3000;

const NOT = "not reported";
const ms = (v: number | null | undefined) => (v === null || v === undefined ? NOT : `${v < 10 ? v.toFixed(2) : v.toFixed(1)} ms`);

function Row({ name, title, children }: { name: string; title: string; children: React.ReactNode }) {
  return (
    <tr title={title}>
      <th scope="row" className="pr-3 text-left font-normal text-text-2">{name}</th>
      <td className="tabular text-right">{children}</td>
    </tr>
  );
}

export default function PerfPanel(p: ProofProps) {
  const { handle } = p;
  const stats = useStageStats(handle, true);
  const gameRate = useGameRate(p.game), g = p.game ? gameStats(p.game) : null;
  // What is not in the stage's own count: read here, the scene's sizes less often (it is walked through for them).
  const [more, setMore] = useState<{ pending: number | null; pick: number | null; terrain: number | null; game: boolean }>({ pending: null, pick: null, terrain: null, game: false });
  const [held, setHeld] = useState<Held | null>(null);
  useEffect(() => {
    const read = () => {
      const stage = handle.current, map = stage?.meters() ?? null;
      setMore((was) => {
        const next = { pending: map?.pending ?? null, pick: map?.pick ?? null, terrain: map?.terrain ?? null, game: stage?.mode === "game" };
        return was.pending === next.pending && was.pick === next.pick && was.terrain === next.terrain && was.game === next.game ? was : next;
      });
    };
    const size = () => {
      const stage = handle.current;
      setHeld((was) => {
        const next = stage ? heldBy(stage.scene) : null;
        return was && next && was.textures === next.textures && was.textureBytes === next.textureBytes && was.shapes === next.shapes && was.meshBytes === next.meshBytes ? was : next;
      });
    };
    (read(), size());
    const fast = setInterval(read, 500), slow = setInterval(size, 2000);
    return () => (clearInterval(fast), clearInterval(slow));
  }, [handle]);

  const [far, setFar] = useShared<number>(GRASS_FAR_KEPT, GRASS_FAR_FIRST);
  const [typed, setTyped] = useState<string | null>(null);
  const keepFar = () => {
    const n = typed === null ? far : Number(typed.trim() || "0");
    setTyped(null);
    if (Number.isFinite(n) && n >= 0 && n <= 100000) setFar(Math.round(n));
  };

  const [mapping, setMapping] = useState(false), copy = useCopy();
  const [busy, setBusy] = useState(false), [result, setResult] = useState<Measured | null>(null), running = useRef(false), [where, setWhere] = useState("");
  useEffect(() => () => void (running.current = false), []);
  const measure = () => {
    const stage = handle.current;
    if (!stage || running.current || stage.mode !== "studio") return;
    running.current = true;
    setBusy(true);
    const number = stage.meters()?.number ?? null;
    setWhere(`${number === null ? "This map" : `Map ${number}`}, from where the camera is`);
    const cpu: number[] = [], gpu: number[] = [], began = performance.now(), first = stage.info.frame;
    let card = stage.info.gpu, skipped = false;
    // After each picture: its own time is known only once all that follows it has run, so it is read at the next one.
    const stop = stage.watch(() => {
      if (skipped) cpu.push(stage.info.cpu);
      skipped = true;
      if (stage.info.gpu !== null && stage.info.gpu !== card) gpu.push((card = stage.info.gpu));
    });
    const again = () => {
      // Another stage, the game's own picture or another map in it: what was drawn so far is of no one view, and is
      // not said.
      const now = performance.now(), gone = handle.current !== stage || stage.mode !== "studio" || (stage.meters()?.number ?? null) !== number;
      if (!running.current || gone || now - began >= MEASURE_MS) {
        stop();
        if (running.current && !gone) setResult(measuredOf(now - began, stage.info.frame - first, cpu, gpu, { calls: stage.info.calls, triangles: stage.info.triangles, shown: stage.info.shown, instances: stage.info.instances }));
        running.current = false;
        return setBusy(false);
      }
      stage.draw();
      requestAnimationFrame(again);
    };
    again();
  };

  return (
    <div className="flex flex-col gap-1.5">
      {more.game ? (
        g ? (
          <table aria-label="The game picture's counts" className="text-2xs">
            <tbody>
              <Row name="Pictures a second" title="The game's own picture, by its tool's count of frames between two of its reports (about twice a second). It draws when something changes, so a still view draws none">{gameRate === null ? NOT : formatCount(gameRate)}</Row>
              <Row name="Tool's time for a picture" title="The time the tool that draws the game's picture spent on its last measured frame: choosing what is in view, the Direct3D calls, the copy">{ms(g.cpu)}</Row>
              <Row name="Graphics card's time" title="The graphics card's own clock for a frame, read a frame or more later. Not reported until one is read, and on a card without such a clock">{ms(g.gpu)}</Row>
              <Row name="Draw calls" title="Draw calls of that frame">{formatCount(g.calls)}</Row>
              <Row name="Instances in view" title="The placements sent to the graphics card in that frame: runs of placements wholly outside the view are left out">{formatCount(g.shown)}</Row>
              <Row name="Instances in all" title="The placements the map and its monsters and NPCs have in the game's picture">{formatCount(g.instances)}</Row>
              <Row name="Triangles" title="Triangles sent to the graphics card in that frame">{formatCount(g.triangles)}</Row>
              <Row name="Textures loaded" title="Textures the tool holds on the graphics card">{formatCount(g.textures)}</Row>
              <Row name="Texture memory" title="Their bytes, with every smaller copy, as the tool made them">{formatBytes(g.textureBytes)}</Row>
              <Row name="Mesh memory" title="The bytes of the vertex, index and placement buffers on the graphics card, the ground's among them">{formatBytes(g.meshBytes)}</Row>
              <Row name="Asset requests waiting" title="The game's picture reads its map whole before it shows it: it has no requests waiting behind a picture, and reports none">{NOT}</Row>
              <Row name="Last pick" title="How long the tool's last pick of a placement took">{ms(g.pick)}</Row>
              <Row name="Last ground update" title="The game's picture reads the map again after an edit: it has no ground update of its own to time">{NOT}</Row>
            </tbody>
          </table>
        ) : (
          <p role="status" className="text-2xs">The game's own picture is shown and has not said its counts yet: they come about twice a second while it draws.</p>
        )
      ) : (
        <table aria-label="The picture's counts" className="text-2xs">
          <tbody>
            <Row name="Pictures a second" title="Pictures drawn in the last second. The picture is drawn when something changes, so a still view draws none: press Measure for a steady reading">{stats.fps === null ? NOT : formatCount(stats.fps)}</Row>
            <Row name="Page's time for a picture" title={`The page's work on the last picture: the studio's own, three.js's, and what follows each picture. ${TARGET} a second leave ${BUDGET.toFixed(1)} ms`}>{ms(stats.cpu)}</Row>
            <Row name="Graphics card's time" title="How long the graphics card took for a picture: the latest one timed (EXT_disjoint_timer_query_webgl2). Not reported where the browser does not measure it">{ms(stats.gpu)}</Row>
            <Row name="Draw calls" title="Draw calls of the last picture">{stats.calls === null ? NOT : formatCount(stats.calls)}</Row>
            <Row name="Instances in view" title="The placed models the main view drew in the last picture: one wholly outside the view is not drawn">{stats.shown === null ? NOT : formatCount(stats.shown)}</Row>
            <Row name="Instances in all" title="The placed models the map draws when all are in view: rows whose model is read, not hidden and not thinned">{stats.instances === null ? NOT : formatCount(stats.instances)}</Row>
            <Row name="Triangles" title="Triangles in the last picture drawn">{stats.triangles === null ? NOT : formatCount(stats.triangles)}</Row>
            <Row name="Textures loaded" title="The textures the graphics card holds for this picture (three.js's count)">{stats.textures === null ? NOT : formatCount(stats.textures)}</Row>
            <Row name="Texture memory" title="The pixels of the textures the picture's materials name, with their smaller copies, each counted once. Worked out from their sizes: the browser does not say what the card uses">{held ? `${formatBytes(held.textureBytes)} in ${formatCount(held.textures)}` : NOT}</Row>
            <Row name="Mesh memory" title="The vertices, indices and instance matrices of the picture's shapes, each counted once">{held ? `${formatBytes(held.meshBytes)} in ${formatCount(held.shapes)} shapes` : NOT}</Row>
            <Row name="Asset requests waiting" title="Models, textures, motions and frames asked of the program and not answered yet">{more.pending === null ? NOT : formatCount(more.pending)}</Row>
            <Row name="Last pick" title="How long the last pick of a placed model took (a click or the pointer resting on the picture)">{ms(more.pick)}</Row>
            <Row name="Last ground update" title="How long the last redrawing of the ground after a terrain tool's stroke took">{ms(more.terrain)}</Row>
          </tbody>
        </table>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={measure} disabled={busy || mapping || more.game} title={`Draws the picture again and again for ${MEASURE_MS / 1000} seconds from where the camera is, and says what each picture took`}>{busy ? "Measuring" : "Measure this view"}</Button>
        {result && !more.game && <Button tone="ghost" onClick={() => copy(measuredText(result, where))} title="Copy what was measured as text">Copy</Button>}
      </div>
      {result && !more.game && (
        <p role="status" className="text-2xs whitespace-pre-line">{measuredText(result, where).split("\n").slice(0, -1).join("\n")}{"\n"}<span className={/does not hold|held the picture back/.test(targetWords(result)) ? "text-warn" : undefined}>{targetWords(result)}</span></p>
      )}
      <WholeMap {...p} off={busy || more.game} busy={setMapping} />
      <label className="flex flex-wrap items-center gap-1.5 text-2xs" title="Grass farther from the camera than this is not drawn. 0: however far. The game's own distance is not known; this is the studio's, for a faster picture">
        Draw grass within
        <input
          aria-label="Draw grass within, in steps; 0 for however far" inputMode="numeric" className="w-16 rounded-sm border border-line bg-bg-1 px-1 py-0.5 text-right tabular"
          value={typed ?? String(far)} onChange={(x) => setTyped(x.target.value)} onBlur={keepFar}
          onKeyDown={(x) => (x.key === "Enter" ? keepFar() : x.key === "Escape" ? setTyped(null) : undefined)}
        />
        steps {far > 0 ? "of the camera" : "(0: however far)"}
      </label>
      <p className="text-2xs text-text-2">
        Counted and timed on this computer as the picture is drawn. The browser draws no faster than the screen shows, so pictures a second say nothing past that; the two times do.
      </p>
    </div>
  );
}
