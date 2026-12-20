// The map tab's proof tools: heat maps, the load overlay, what changed between two versions and camera spots, one panel
// open at a time and each loaded when it opens; and the "walked since edit" mark, red after a save that changed the
// walls, areas, portals or ground until someone presses "I walked it".
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { Activity, Box, Camera, Flame, Footprints, GitCompare, Gauge, Mountain, Network } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { useApp } from "../../../stores/app";
import { Button } from "../../../components/ui/primitives";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { whenText } from "../worldWords";
import { isRed, proofApi, RECORDED, type Mark } from "./proofApi";
import type { ProofProps } from "./shared";

const HeatPanel = lazy(() => import("./HeatPanel"));
const LoadPanel = lazy(() => import("./LoadPanel"));
const DiffPanel = lazy(() => import("./DiffPanel"));
const SpotsPanel = lazy(() => import("./SpotsPanel"));
const SlopePanel = lazy(() => import("./SlopePanel"));
const CollisionPanel = lazy(() => import("./CollisionPanel"));
const DependsPanel = lazy(() => import("./DependsPanel"));
const PerfPanel = lazy(() => import("../perf/PerfPanel"));

type Shown = "heat" | "load" | "diff" | "spots" | "slope" | "collision" | "depends" | "perf";
/** What is open: a panel, or "walked", the walked mark alone, which only the workspace's menus open. */
type Open = Shown | "walked" | null;
const PANELS: [Shown, string, typeof Flame, string][] = [
  ["heat", "Heat", Flame, "Monsters, their level, and exp and drops an hour, coloured on the ground"],
  ["load", "Load", Gauge, "Where the most monsters, placed models or effects stand together, and what the placed models cost to draw"],
  ["slope", "Slope", Mountain, "The ground coloured by how steep it is"],
  ["collision", "Collision", Box, "The collision meshes of the placed models, which the game collides with and never draws"],
  ["depends", "Dependencies", Network, "What this map's models need to be drawn, and what names each model and texture"],
  ["diff", "Changes", GitCompare, "What moved, appeared or went away between two versions, on the map"],
  ["spots", "Camera spots", Camera, "Named views of this map"],
  ["perf", "Performance", Activity, "What the picture takes to draw, counted and timed on this computer: pictures a second, the page's and the graphics card's time, draw calls, instances, triangles, memory"],
];

/** The map's walked mark, read again after each record of its history. */
function useWalked(map: ProofProps["map"]) {
  const [mark, setMark] = useState<Mark | null>(null);
  const toast = useApp((s) => s.toast);
  const read = useCallback(() => {
    proofApi.walked(map).then(setMark, (x: unknown) => toast("warn", `The map's walked mark cannot be read: ${errorMessage(x)}`));
  }, [map, toast]);
  useEffect(() => {
    read();
    window.addEventListener(RECORDED, read);
    return () => window.removeEventListener(RECORDED, read);
  }, [read]);
  const walked = () => proofApi.walkedNow(map).then(setMark, (x: unknown) => toast("warn", errorMessage(x)));
  return { mark, walked };
}

/** `tool`: the key the workspace's menus open a panel by; each is then a floating window, and the buttons are not drawn. */
export default function ProofTools({ tool, ...p }: ProofProps & { tool?: string }) {
  const [open, setOpen] = useShared<Open>(tool, null);
  const { mark, walked } = useWalked(p.map);
  const red = isRed(mark);
  const Panel = open === "heat" ? HeatPanel : open === "load" ? LoadPanel : open === "diff" ? DiffPanel : open === "spots" ? SpotsPanel : open === "slope" ? SlopePanel : open === "collision" ? CollisionPanel : open === "depends" ? DependsPanel : open === "perf" ? PerfPanel : null;
  const alert = red && mark && (
    <div role="alert" className="flex flex-wrap items-center gap-2 rounded-sm border border-err/40 bg-err/10 px-2 py-1 text-err">
      <span>Not walked since {mark.what.join(", ") || "an edit"} changed{mark.edited !== null ? ` (${whenText(mark.edited)})` : ""}.</span>
      <Button icon={Footprints} onClick={() => void walked()} title="Say you walked the map in the game after its last edit">I walked it</Button>
    </div>
  );
  const panel = Panel && (
    <Suspense fallback={null}>
      <Panel {...p} />
    </Suspense>
  );
  // Opened by the workspace's menus, it is the window alone; closed, nothing but the red mark, which is never hidden.
  if (tool)
    return !panel && open !== "walked" ? (
      alert ? <div className="pointer-events-auto absolute top-2 left-1/2 max-w-[80%] -translate-x-1/2 rounded-sm bg-bg-0 text-xs">{alert}</div> : null
    ) : (
      <Float tool={tool} title={PANELS.find(([to]) => to === open)?.[1] ?? "Proof"}>
        <div className="flex max-w-xl flex-col gap-1.5 px-2 py-1.5 text-xs text-text-1">
          {alert}
          {open === "walked" && !alert && <p role="status">{mark ? "No edit since it was last walked." : "The walked mark is not read yet."}</p>}
          {panel}
        </div>
      </Float>
    );
  return (
    <div role="group" aria-label="Proof" className="flex max-w-xl flex-col gap-1.5 rounded-md border border-line bg-bg-0/90 px-2 py-1.5 text-xs text-text-1">
      {alert}
      <div className="flex flex-wrap items-center gap-1">
        {PANELS.map(([to, name, icon, title]) => (
          <Button key={to} icon={icon} aria-pressed={open === to} tone={open === to ? undefined : "ghost"} onClick={() => setOpen(open === to ? null : to)} title={title}>
            {name}
          </Button>
        ))}
      </div>
      {panel}
    </div>
  );
}
