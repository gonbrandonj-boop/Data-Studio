// The tabs by last use, shown while Ctrl is held and Tab walks them (Direction D v31, C4; DESK-007). The keys are
// taken here: Ctrl+Tab steps back through the tabs by last use, with Shift the other way, and letting Ctrl go stays
// on the one reached. Ctrl+Shift+T opens the closed tab again. A dialog keeps its own Tab key.
import { useEffect } from "react";
import { useApp } from "../stores/app";

/** The walk's keys, for the whole window. */
export function useTabKeys(): void {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.metaKey || e.isComposing) return;
      const s = useApp.getState();
      if (e.code === "Tab") {
        // A dialog's Tab moves inside it, with Ctrl too.
        if (document.querySelector('[role="dialog"], [aria-modal]')) return;
        e.preventDefault();
        e.stopPropagation();
        s.walkTabs(e.shiftKey ? -1 : 1);
        return;
      }
      if (e.code === "KeyT" && e.shiftKey && !e.repeat) {
        if (document.querySelector('[role="dialog"], [aria-modal]')) return;
        e.preventDefault();
        const why = s.reopenTab();
        if (why) s.toast("warn", why);
      }
    };
    // Ctrl let go ends the walk, wherever the focus is by then; so does the window losing the keyboard.
    const onUp = (e: KeyboardEvent) => e.key === "Control" && useApp.getState().endWalk();
    const away = () => useApp.getState().endWalk();
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onUp, true);
    window.addEventListener("blur", away);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onUp, true);
      window.removeEventListener("blur", away);
    };
  }, []);
}

/** The list of the walk: the tab reached is lit. It takes no pointer and no focus; the keys above move it. */
export function TabWalk() {
  const walk = useApp((s) => s.tabWalk);
  const tabs = useApp((s) => s.tabs);
  if (!walk) return null;
  const byKey = new Map(tabs.map((t) => [t.key, t]));
  return (
    <div className="tab-walk studio-pop" role="status" aria-label={`Tabs by last use: ${byKey.get(walk.order[walk.at] ?? "")?.title ?? ""}, ${walk.at + 1} of ${walk.order.length}`}>
      <div className="tab-walk-head">Tabs by last use</div>
      <ol>
        {walk.order.map((key, i) => (
          <li key={key} data-at={i === walk.at || undefined}>
            <span className="truncate">{byKey.get(key)?.title ?? key}</span>
            {i === walk.at && <small>here</small>}
          </li>
        ))}
      </ol>
      <div className="tab-walk-foot">Tab goes on · Shift+Tab back · let Ctrl go to stay</div>
    </div>
  );
}
