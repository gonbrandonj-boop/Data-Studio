// The line under the Properties panel while the selected row is not as its table was last saved (Direction D v31's
// record footer, studio15.jsx:45-53, and the head of its changes view, studio3.jsx:183): at the left where the change
// goes, which shows the row's edited fields alone when pressed and every field again from there; at the right the step
// that takes it there. The reference stages a record's fields; the studio's value is in the table at once, so the step
// is the table's own save (recordForm.ts `rowFooter` has the words, and says it is of every row).

import { useLayoutEffect, useRef } from "react";
import { ArrowLeft, ChevronRight, FileBox, Save } from "lucide-react";
import { Button, cx } from "../../components/ui/primitives";
import type { RowFooterSaid } from "./recordForm.ts";

/** Drawn only while there is something to say (`said`, of `rowFooter`): the panel takes it out when there is not, so
 *  that it goes as a whole. `shown`: only the edited fields are shown. `home`: called when the line goes while it has
 *  the keyboard (the row was saved from it), to hand the keyboard on. */
export function RowFooter(p: { said: RowFooterSaid; shown: boolean; onShow: () => void; onSave: () => void; home: () => void }) {
  const { said } = p;
  const line = useRef<HTMLDivElement>(null);
  const home = useRef(p.home);
  useLayoutEffect(() => { home.current = p.home; });
  useLayoutEffect(() => {
    const el = line.current;
    // The line takes 40 from the fields as it comes: the field being typed in stays in sight.
    const at = document.activeElement;
    if (el && at instanceof HTMLElement && el.parentElement?.contains(at) && !el.contains(at)) at.scrollIntoView({ block: "nearest" });
    // When the line goes this runs before it is taken out of the page, so what has the keyboard is still known.
    return () => { if (el?.contains(document.activeElement)) home.current(); };
  }, []);
  return (
    <div ref={line} data-row-footer={p.shown ? "edits" : "row"} className="flex h-10 flex-none items-center gap-1 border-t border-line bg-bg-1 px-[11px]">
      {/* One button in every state, so the keyboard stays on it: off (a new row has no fields to show alone) it says why. */}
      <button type="button" title={said.title} aria-label={`${said.text}: ${said.press ? (p.shown ? "show every field again" : "show only the edited fields") : "nothing to show alone"}`} aria-pressed={p.shown} aria-disabled={said.press ? undefined : true} onClick={() => said.press && p.onShow()}
        className={cx("flex h-7 min-w-0 items-center gap-1.5 rounded-sm px-1 text-xs text-text-1 outline-none focus-visible:ring-1 focus-visible:ring-gold", said.press ? "hover:text-gold" : "cursor-default")}>
        {p.shown ? <ArrowLeft size={14} aria-hidden className="shrink-0" /> : <FileBox size={14} aria-hidden className="shrink-0" />}
        {/* A panel at its narrowest (320) has room for the count and the save: the table's name is read out, and in the hint. */}
        <span className="min-w-0 truncate">{said.lead}{said.text !== said.lead && <span className="@max-[359px]/props:sr-only">{said.text.slice(said.lead.length)}</span>}</span>
        {said.press && !p.shown && <ChevronRight size={13} aria-hidden className="shrink-0" />}
      </button>
      <div className="min-w-2 flex-1" />
      {/* Off, it keeps the keyboard and says why: a disabled button would drop both. */}
      <Button tone="tinted" icon={Save} className={cx("h-7! shrink-0 px-2!", said.off !== null && "opacity-[.43]")} aria-disabled={said.off !== null ? true : undefined} title={said.off ?? said.saveTitle} onClick={() => said.off === null && p.onSave()}>{said.save}</Button>
    </div>
  );
}
