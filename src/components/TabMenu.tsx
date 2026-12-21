// The menu of a tab: Close, Close others, and its place among the window's two areas.
import { ContextMenu } from "../features/table/ContextMenu";
import { isMapTab, useApp } from "../stores/app";
import { areaOf, canGoBeside } from "./panes";
import { othersOf } from "./tabRules";

export type TabMenuAt = { key: string; x: number; y: number; from: HTMLElement | null };

/** A tab whose work would be lost asks; here it stays open instead, so one click answers no question for many tabs. */
function closeOthers(keep: string): void {
  const { tabs, closeTab, toast } = useApp.getState();
  const say = (titles: string[]) => toast("warn", `Still open, with work that is not saved: ${titles.join(", ")}`);
  const held: string[] = [];
  let asking = true;
  // A refused auto-save answers only later, by itself.
  for (const key of othersOf(tabs, keep)) closeTab(key, false, false, (title) => void (asking ? held.push(title) : say([title])));
  asking = false;
  if (held.length) say(held);
}

/** The tab goes beside the others, or back among them; a tab that cannot go says why. */
function place(key: string, to: 0 | 1): void {
  const { moveTab, toast } = useApp.getState();
  const why = moveTab(key, to);
  if (why) toast("warn", why);
}

export default function TabMenu({ at, onClose }: { at: TabMenuAt; onClose: () => void }) {
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const layout = useApp((s) => s.layout);
  const narrow = useApp((s) => s.narrow);
  const tab = tabs.find((t) => t.key === at.key);
  const beside = areaOf(layout, at.key) === 1;
  const items = [
    ...(at.key === "dashboard" ? [] : [{ action: "close" as const, label: "Close" }]),
    ...(othersOf(tabs, at.key).length ? [{ action: "others" as const, label: "Close others" }] : []),
    ...(beside ? [{ action: "back" as const, label: "Move back to the first area", shortcut: "Ctrl+\\" }] : []),
    ...(!beside && !narrow && tab && canGoBeside(tab, isMapTab(tab, tables)) ? [{ action: "beside" as const, label: "Show beside the others", shortcut: "Ctrl+\\" }] : []),
    ...(layout.side.length ? [{ action: "one" as const, label: "One area again" }] : []),
    // Always there: the way back from any arrangement of the areas, the right drawer and the left rail.
    { action: "reset" as const, label: "Reset layout" },
  ];
  const close = () => (onClose(), at.from?.isConnected && at.from.focus());
  return (
    <ContextMenu
      label="Tab menu"
      x={at.x}
      y={at.y}
      items={items}
      onClose={close}
      onAction={(act) => {
        close();
        if (act === "close") useApp.getState().closeTab(at.key);
        else if (act === "others") closeOthers(at.key);
        else if (act === "one") useApp.getState().resetLayout();
        else if (act === "reset") useApp.getState().resetWorkspace();
        else place(at.key, act === "beside" ? 1 : 0);
      }}
    />
  );
}
