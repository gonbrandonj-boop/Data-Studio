// What the 3D box says of the game view: starting, updating and shown, and once
// the tool stopped, why, with [Start again] and [Studio view]. Both map pages show it at the box's bottom left.

import { Box, RotateCcw } from "lucide-react";
import { Button } from "../../components/ui/primitives";
import { keyText, useMapKeys, type CommandId } from "../../lib/keyBindings";
import type { GameView } from "./useGameView";

const CHIP = "studio-hud rounded-sm px-3 py-1.5 text-2xs text-text-1";

/** How flyCamera flies, on every 3D map that does, with the fly keys in force (W A S D and Q E, unless changed). */
export function FlyHint() {
  const keys = useMapKeys(), say = (...ids: CommandId[]) => ids.map((id) => keyText(keys[id])).join(" ");
  return <p className={CHIP}>Right mouse to look, {say("flyForward", "flyLeft", "flyBack", "flyRight")} and {say("flyDown", "flyUp")} to fly, wheel for speed</p>;
}

/** `onStudio`: [Studio view]. */
export function GameViewWords({ view, onStudio }: { view: Pick<GameView, "seen" | "again">; onStudio?: () => void }) {
  const says = view.seen;
  const busy = says?.state === "starting" ? "Starting the game view…" : says?.state === "updating" ? "Updating the game view…" : null;
  return (
    <>
      {says?.state === "stopped" && (
        <div role="alert" className="studio-hud pointer-events-auto flex max-w-md flex-col items-start gap-2 rounded-md p-3 text-sm text-text-1">
          <p>The game view stopped: {says.reason ?? "The view tool stopped"}</p>
          <div className="flex gap-2">
            <Button icon={RotateCcw} onClick={view.again}>Start again</Button>
            <Button icon={Box} onClick={onStudio}>Studio view</Button>
          </div>
        </div>
      )}
      {/* A first `open` can take 30 s; the studio view stays meanwhile. */}
      <p role="status" className={busy ? CHIP : "sr-only"}>{busy ?? (says?.state === "ready" ? "The game view is shown" : "")}</p>
    </>
  );
}
