// Whether Review changes is on screen now (frame.ts `reviewOnScreen`), from the tabs the window shows.
import { aloneTabs, useApp } from "../../stores/app";
import { shownAll } from "../../components/panes";
import { useReviewAsk } from "./ask";
import { reviewOnScreen } from "./frame";

export function useReviewOnScreen(): boolean {
  const tableId = useReviewAsk((s) => s.tableId);
  const at = useReviewAsk((s) => s.at);
  return useApp((s) => {
    if (tableId === null) return false;
    const own = s.tabs.filter((t) => t.tableId === tableId).map((t) => t.key);
    const open = s.tabs.map((t) => t.key);
    return reviewOnScreen(shownAll(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow)), open, at, own);
  });
}
