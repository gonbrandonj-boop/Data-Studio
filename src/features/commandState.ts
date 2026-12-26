// Whether a command that switches something is on now, so a menu can mark it (components/MenuBar.tsx). Apart from the
// handlers (commands.ts), which name each command once.
import { hasDetails } from "../components/Shell";
import { useFrame } from "../components/frame/frame";
import { useSurface } from "../components/surface";
import { useApp } from "../stores/app";
import type { CommandId } from "./commandRules";
import type { Place } from "./drawer/place";
import { isOpen, subjectOf } from "./drawer/rules";

/** Details is shown for the tab in front. */
export function detailsOn(): boolean {
  const s = useApp.getState();
  const front = s.tabs.find((t) => t.key === s.activeTab);
  return isOpen(s.drawer, subjectOf(front, hasDetails(s, front)));
}

/** Details is shown, and stands at `place`. */
const detailsAt = (place: Place) => (): boolean => detailsOn() && useApp.getState().placing.place === place;

const bottomOn =(tab: "logs" | "jobs" | "said" | "shelf") => (): boolean => useApp.getState().bottomOpen && useApp.getState().bottomTab === tab;

const ON: Partial<Record<CommandId, () => boolean>> = {
  "view.details": detailsOn,
  "details.right": detailsAt("right"),
  "details.left": detailsAt("left"),
  "details.below": detailsAt("below"),
  "details.float": detailsAt("float"),
  "details.fold": () => detailsOn() && useApp.getState().placing.folded,
  "view.surface": () => useSurface.getState().max,
  "view.output": bottomOn("logs"),
  "view.jobs": bottomOn("jobs"),
  "view.messages": bottomOn("said"),
  "view.shelf": bottomOn("shelf"),
  "go.records": () => useFrame.getState().records,
};

/** On or off now; null for a command that switches nothing. */
export const isOn = (id: CommandId): boolean | null => ON[id]?.() ?? null;
