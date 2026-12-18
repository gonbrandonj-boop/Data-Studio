// The map tab's proof tools: heat maps, the load overlay, what changed between two versions and camera spots, one panel
// open at a time and each loaded when it opens; and the "walked since edit" mark, red after a save that changed the
// walls, areas, portals or ground until someone presses "I walked it".
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { Camera, Flame, Footprints, GitCompare, Gauge } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { useApp } from "../../../stores/app";
import { Button } from "../../../components/ui/primitives";
import { whenText } from "../worldWords";
import { isRed, proofApi, RECORDED, type Mark } from "./proofApi";
import type { ProofProps } from "./shared";

const HeatPanel = lazy(() => import("./HeatPanel"));
const LoadPanel = lazy(() => import("./LoadPanel"));
const DiffPanel = lazy(() => import("./DiffPanel"));
const SpotsPanel = lazy(() => import("./SpotsPanel"));

type Open = "heat" | "load" | "diff" | "spots" | null;
const PANELS: [Exclude<Open, null>, string, typeof Flame, string][] = [
  ["heat", "Heat", Flame, "Monsters, their level, and exp and drops an hour, coloured on the ground"],
  ["load", "Load", Gauge, "Where the most monsters, placed models or effects stand together"],
  ["diff", "Changes", GitCompare, "What moved, appeared or went away between two versions, on the map"],
  ["spots", "Camera spots", Camera, "Named views of this map"],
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

export default function ProofTools(p: ProofProps) {
  const [open, setOpen] = useState<Open>(null);
  const { mark, walked } = useWalked(p.map);
  const red = isRed(mark);
  const Panel = open === "heat" ? HeatPanel : open === "load" ? LoadPanel : open === "diff" ? DiffPanel : open === "spots" ? SpotsPanel : null;
  return (
    <div role="group" aria-label="Proof" className="flex max-w-xl flex-col gap-1.5 rounded-md border border-line bg-bg-0/90 px-2 py-1.5 text-xs text-text-1">
      {red && mark && (
        <div role="alert" className="flex flex-wrap items-center gap-2 rounded-sm border border-err/40 bg-err/10 px-2 py-1 text-err">
          <span>Not walked since {mark.what.join(", ") || "an edit"} changed{mark.edited !== null ? ` (${whenText(mark.edited)})` : ""}.</span>
          <Button icon={Footprints} onClick={() => void walked()} title="Say you walked the map in the game after its last edit">I walked it</Button>
        </div>
      )}
      <div className="flex flex-wrap items-center gap-1">
        {PANELS.map(([to, name, icon, title]) => (
          <Button key={to} icon={icon} aria-pressed={open === to} tone={open === to ? undefined : "ghost"} onClick={() => setOpen(open === to ? null : to)} title={title}>
            {name}
          </Button>
        ))}
      </div>
      {Panel && (
        <Suspense fallback={null}>
          <Panel {...p} />
        </Suspense>
      )}
    </div>
  );
}
