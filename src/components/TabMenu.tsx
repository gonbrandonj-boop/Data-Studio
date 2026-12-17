// The menu of a tab: Close, and Close others.
import { ContextMenu } from "../features/table/ContextMenu";
import { useApp } from "../stores/app";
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

export default function TabMenu({ at, onClose }: { at: TabMenuAt; onClose: () => void }) {
  const tabs = useApp((s) => s.tabs);
  const items = [
    ...(at.key === "dashboard" ? [] : [{ action: "close" as const, label: "Close" }]),
    ...(othersOf(tabs, at.key).length ? [{ action: "others" as const, label: "Close others" }] : []),
  ];
  const close = () => (onClose(), at.from?.isConnected && at.from.focus());
  if (items.length === 0) return null;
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
        else closeOthers(at.key);
      }}
    />
  );
}
