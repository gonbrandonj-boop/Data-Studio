import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ListTree, Settings2, type LucideIcon } from "lucide-react";

/** Index the rendered panels, so the page lists only the sections it shows. */
export function SettingsPage({ title, subtitle, children, actions, icon: Icon = Settings2 }: { title: string; subtitle: string; children: ReactNode; actions?: ReactNode; icon?: LucideIcon }) {
  const content = useRef<HTMLDivElement>(null);
  const [sections, setSections] = useState<HTMLElement[]>([]);
  const [active, setActive] = useState(0);
  useLayoutEffect(() => {
    const body = content.current!;
    const read = () => setSections(Array.from(body.querySelectorAll<HTMLElement>(":scope > [data-panel]")));
    const changes = new MutationObserver(read);
    read();
    changes.observe(body, { childList: true });
    return () => changes.disconnect();
  }, []);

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
      <div className="studio-heading flex flex-wrap items-center gap-3 border-b border-line px-6 py-4">
        <Icon size={20} strokeWidth={1.65} className="text-gold" />
        <h1 className="shrink-0 text-[21px] font-semibold tracking-tight">{title}</h1>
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
          <div ref={content} className="mx-auto flex max-w-[990px] flex-col gap-4 px-5 py-5">{children}</div>
        </div>
      </div>
    </div>
  );
}
