// The menu of a tab: Close and the bulk closes, its pin, its place in the row, and its place among the window's
// areas (one to four).
import { ContextMenu } from "../features/table/ContextMenu";
import { isMapTab, useApp } from "../stores/app";
import { AREA_NAMES, areaOf, canGoBeside, type Area } from "./panes";
import { othersOf, reopenable, rightOf } from "./tabRules";

export type TabMenuAt = { key: string; x: number; y: number; from: HTMLElement | null };

/** A tab whose work would be lost asks; here it stays open instead, so one click answers no question for many tabs. */
function closeMany(keys: string[]): void {
  const { closeTab, toast } = useApp.getState();
  const say = (titles: string[]) => toast("warn", `Still open, with work that is not saved: ${titles.join(", ")}`);
  const held: string[] = [];
  let asking = true;
  // A refused auto-save answers only later, by itself.
  for (const key of keys) closeTab(key, false, false, (title) => void (asking ? held.push(title) : say([title])));
  asking = false;
  if (held.length) say(held);
}

/** The tab goes beside the others, or back among them; a tab that cannot go says why. */
function place(key: string, to: Area): void {
  const { moveTab, toast } = useApp.getState();
  const why = moveTab(key, to);
  if (why) toast("warn", why);
}

export default function TabMenu({ at, onClose }: { at: TabMenuAt; onClose: () => void }) {
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const layout = useApp((s) => s.layout);
  const narrow = useApp((s) => s.narrow);
  const closed = useApp((s) => s.closed);
  const archives = useApp((s) => s.archives);
  const tab = tabs.find((t) => t.key === at.key);
  const home = at.key === "dashboard";
  const own = areaOf(layout, at.key);
  const beside = own !== 0;
  // The areas in use, and the further ones this tab may go to: each one in use but its own, and the next free one.
  const used = 1 + [layout.side, layout.third ?? [], layout.fourth ?? []].filter((l) => l.length > 0).length;
  const may = !narrow && !!tab && canGoBeside(tab, isMapTab(tab, tables));
  // A tab alone in its area would only give its place away by moving to a new one.
  const lone = beside && tabs.filter((t) => areaOf(layout, t.key) === own).length === 1;
  const further = ([1, 2, 3] as const).filter((a) => may && used > 1 && a !== own && a <= Math.min(used, 3) && !(a === 1 && own === 0) && !(a === used && lone));
  // Its neighbours in its own group of the row (pinned among pinned, the others after them): where it can be moved.
  const group = tabs.filter((t) => t.key !== "dashboard" && !t.pinned === !tab?.pinned);
  const index = group.findIndex((t) => t.key === at.key);
  const again = reopenable(closed, new Set(Object.keys(archives).map(Number)));
  const items = [
    ...(home ? [] : [{ action: "close" as const, label: "Close" }]),
    ...(othersOf(tabs, at.key).length ? [{ action: "others" as const, label: "Close others" }] : []),
    ...(rightOf(tabs, at.key).length ? [{ action: "right" as const, label: "Close to the right" }] : []),
    ...(again ? [{ action: "again" as const, label: `Open again: ${again.title}`, shortcut: "Ctrl+Shift+T" }] : []),
    ...(home || !tab ? [] : [{ action: "pin" as const, label: tab.pinned ? "Let the pin go" : "Pin", group: 2 }]),
    ...(tab?.preview ? [{ action: "keep" as const, label: "Keep open", group: 2 }] : []),
    ...(index > 0 ? [{ action: "left" as const, label: "Move left in the row", group: 2 }] : []),
    ...(index >= 0 && index < group.length - 1 ? [{ action: "rightward" as const, label: "Move right in the row", group: 2 }] : []),
    ...(beside ? [{ action: "back" as const, label: "Move back to the first area", shortcut: "Ctrl+\\", group: 3 }] : []),
    ...(!beside && !narrow && tab && canGoBeside(tab, isMapTab(tab, tables)) ? [{ action: "beside" as const, label: "Show beside the others", shortcut: "Ctrl+\\", group: 3 }] : []),
    ...further.map((a) => ({ action: `to${a}` as const, label: a < used ? `Move to the ${AREA_NAMES[a]} area` : `Move to a new area, the ${AREA_NAMES[a]}`, group: 3 })),
    ...(layout.side.length ? [{ action: "one" as const, label: "One area again", group: 3 }] : []),
    // Always there: the way back from any arrangement of the areas, the right drawer and the left rail.
    { action: "reset" as const, label: "Reset layout", group: 3 },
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
        const s = useApp.getState();
        if (act === "close") s.closeTab(at.key);
        else if (act === "others") closeMany(othersOf(s.tabs, at.key));
        else if (act === "right") closeMany(rightOf(s.tabs, at.key));
        else if (act === "again") {
          const why = s.reopenTab();
          if (why) s.toast("warn", why);
        } else if (act === "pin") s.pinTab(at.key, !tab?.pinned);
        else if (act === "keep") s.keepTab(at.key);
        // Before the neighbour on the left; or before the one after the neighbour on the right (none: the row's end).
        else if (act === "left") s.placeTab(at.key, group[index - 1]?.key ?? null);
        else if (act === "rightward") s.placeTab(at.key, group[index + 2]?.key ?? null);
        else if (act === "one") s.resetLayout();
        else if (act === "reset") s.resetWorkspace();
        else if (act === "to1" || act === "to2" || act === "to3") place(at.key, Number(act.slice(2)) as Area);
        else place(at.key, act === "beside" ? 1 : 0);
      }}
    />
  );
}
