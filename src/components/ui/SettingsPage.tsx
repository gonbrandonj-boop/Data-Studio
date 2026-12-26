import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ListTree, Search, Settings2, type LucideIcon } from "lucide-react";
import { settingMatches } from "./settingsSearch";
import { cx } from "./primitives";

/** Hide the panels (groups) the query leaves nothing of. A panel's own words, group name included, are
 *  its heading and text; rows marked `data-setting` are filtered one by one instead. Returns the shown ones. */
function filterPanels(body: HTMLElement, query: string): HTMLElement[] {
  const shown: HTMLElement[] = [];
  for (const panel of body.querySelectorAll<HTMLElement>(":scope > [data-panel]")) {
    const group = panel.dataset.panel;
    const rows = Array.from(panel.querySelectorAll<HTMLElement>("[data-setting]"));
    const groupHit = settingMatches(query, group);
    let any = groupHit || (rows.length === 0 && settingMatches(query, group, panel.textContent));
    for (const row of rows) {
      const hit = groupHit || settingMatches(query, group, row.textContent);
      row.style.display = hit ? "" : "none";
      any ||= hit;
    }
    panel.hidden = !any;
    if (any) shown.push(panel);
  }
  return shown;
}

/** Index the rendered panels, so the page lists only the sections it shows. */
const FLAT =
  "[&_.studio-panel]:rounded-none [&_.studio-panel]:border-0 [&_.studio-panel]:bg-transparent [&_.studio-panel]:shadow-none " +
  "[&_.studio-panel>header]:min-h-8 [&_.studio-panel>header]:bg-none [&_.studio-panel>header]:px-0 [&_.studio-panel>header]:py-1 " +
  "[&_.studio-panel>.studio-panel-content]:px-0 [&_.studio-panel>.studio-panel-content]:pt-3 [&_.studio-panel>.studio-panel-content]:pb-0";

export function SettingsPage({ title, subtitle, children, actions, icon: Icon = Settings2 }: { title: string; subtitle: string; children: ReactNode; actions?: ReactNode; icon?: LucideIcon }) {
  const content = useRef<HTMLDivElement>(null);
  const [sections, setSections] = useState<HTMLElement[]>([]);
  const [active, setActive] = useState(0);
  const [query, setQuery] = useState("");
  useLayoutEffect(() => {
    const body = content.current!;
    // Only content changes re-filter; the filter itself changes attributes, so it cannot loop.
    const read = () => {
      const shown = filterPanels(body, query);
      setSections((old) => (old.length === shown.length && old.every((p, i) => p === shown[i]) ? old : shown));
    };
    const changes = new MutationObserver(read);
    read();
    changes.observe(body, { childList: true, subtree: true, characterData: true });
    return () => changes.disconnect();
  }, [query]);

  useLayoutEffect(() => {
    const box = content.current!.parentElement!;
    const update = () => {
      const top = box.getBoundingClientRect().top + 32;
      let section = 0;
      for (const [i, panel] of sections.entries()) {
        if (panel.getBoundingClientRect().top > top) break;
        section = i;
      }
      const bottom = box.scrollTop > 0 && box.scrollHeight - box.scrollTop <= box.clientHeight + 2;
      setActive(bottom ? Math.max(0, sections.length - 1) : section);
    };
    const size = new ResizeObserver(update);
    size.observe(box);
    box.addEventListener("scroll", update);
    update();
    return () => { size.disconnect(); box.removeEventListener("scroll", update); };
  }, [sections]);

  const jump = (index: number) => {
    const section = sections[index];
    if (!section) return;
    section.scrollIntoView({ block: "start" });
    section.tabIndex = -1;
    section.focus({ preventScroll: true });
  };
  return (
    <div className="@container/settings flex h-full flex-col">
      <div className="studio-heading flex min-h-12 flex-wrap items-center gap-3 border-b border-line px-3 py-1.5">
        <Icon size={18} strokeWidth={1.65} className="text-gold" />
        <h1 className="shrink-0 text-md font-semibold tracking-tight">{title}</h1>
        <span className="min-w-0 flex-1 truncate border-l border-line-strong pl-3 text-sm text-text-2" title={subtitle}>{subtitle}</span>
        <select className="h-8 max-w-[36%] rounded-sm border border-line-strong bg-bg-2 px-2 text-xs @min-[1070px]/settings:hidden"
          aria-label="Go to section" value={active} onChange={(e) => jump(Number(e.target.value))}>
          {sections.map((s, i) => <option key={i} value={i}>{s.dataset.panel}</option>)}
        </select>
        {actions}
      </div>
      <div className="mx-auto flex min-h-0 w-full max-w-[1270px] flex-1">
        <nav aria-label={`${title} sections`} className="hidden w-[232px] shrink-0 flex-col gap-0.5 overflow-auto border-r border-line px-4 pt-6 pb-4 @min-[1070px]/settings:flex">
          <div className="mb-3 flex items-center gap-2 px-2 text-xs font-medium text-text-2"><ListTree size={15} />Sections</div>
          {sections.map((s, i) => (
            <button type="button" key={i} aria-current={active === i ? "location" : undefined} onClick={() => jump(i)}
              className="min-h-9 shrink-0 rounded-sm px-2.5 text-left text-xs font-medium text-text-1 hover:bg-bg-3 aria-[current=location]:bg-gold/10 aria-[current=location]:text-gold">
              {s.dataset.panel}
            </button>
          ))}
        </nav>
        <div className="min-w-0 flex-1 overflow-auto scroll-pt-5">
          <div className="mx-auto max-w-[990px] px-5 pt-5">
            <label className="flex h-9 items-center gap-2 rounded-sm border border-line-strong bg-bg-2 px-2.5 text-text-2 focus-within:border-gold/70">
              <Search size={15} aria-hidden />
              <input type="search" aria-label="Search settings" placeholder="Search settings" value={query} autoComplete="off"
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => { if (e.key === "Escape" && query) { e.preventDefault(); e.stopPropagation(); setQuery(""); } }}
                className="min-w-0 flex-1 bg-transparent text-sm text-text-0 placeholder:text-text-3 focus:outline-none" />
            </label>
            {query.trim() && sections.length === 0 && <p role="status" className="pt-4 text-sm text-text-2">No settings match &ldquo;{query.trim()}&rdquo;.</p>}
          </div>
          {/* Sections, not cards (docs/REDESIGN.md, D22): a heading with a hairline under it and the controls below. The
              shared Panel is drawn flat here; elsewhere it keeps its box. */}
          <div ref={content} className={cx("mx-auto flex max-w-[990px] flex-col gap-6 px-5 py-5", FLAT)}>{children}</div>
        </div>
      </div>
    </div>
  );
}
