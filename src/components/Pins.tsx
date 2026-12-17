// Quick edit's first rows: the tables and records the user pinned, and a button to pin what is in front.
import { useEffect, useState } from "react";
import { Pin as PinIcon, X } from "lucide-react";
import { errorMessage } from "../lib/api";
import { openPin, pin, recordPin, selectedIn, tablePin, unpin } from "../lib/openPin";
import { samePin, savedPins, type Pin } from "../lib/pins";
import { useApp } from "../stores/app";
import { ROW } from "./QuickEdit";
import { cx, IconButton } from "./ui/primitives";

/** `onRows`: the rows changed, so the keyboard goes to the first one. */
export default function Pins({ run, onRows }: { run: (what: () => Promise<unknown>) => void; onRows: () => void }) {
  const info = useApp((s) => s.tables[s.tabs.find((t) => t.key === s.activeTab)?.tableId ?? -1]);
  const toast = useApp((s) => s.toast);
  const [pins, setAll] = useState(savedPins);
  const [front, setFront] = useState<Pin[]>([]);

  useEffect(() => {
    let live = true;
    if (!info) return setFront([]);
    const table = tablePin(info);
    selectedIn(info.tableId).then(
      (at) => live && setFront(table ? [table, at && recordPin(table, at)].filter((p) => p !== null) : []),
      (e: unknown) => live && toast("error", errorMessage(e)),
    );
    return () => void (live = false);
  }, [info, toast]);
  useEffect(onRows, [pins]); // eslint-disable-line react-hooks/exhaustive-deps

  const change = (what: () => void) => {
    try {
      what();
      setAll(savedPins());
    } catch (e) {
      toast("error", `The pins were not kept: ${errorMessage(e)}`);
    }
  };
  const toPin = front.filter((f) => !pins.some((p) => samePin(p, f)));
  return (
    <div>
      <h2 className="px-2.5 py-1 text-xs font-medium text-text-0">Pinned</h2>
      {pins.map((p) => (
        <div key={`${p.kind}|${p.home}|${p.file}|${p.record?.list}|${p.record?.key}`} className="flex items-center gap-1">
          <button type="button" title={[p.name, p.sub || p.file].join("\n")} className={cx(ROW, "flex-1")} onClick={() => run(() => openPin(p))}>
            <span className="min-w-0 flex-1 truncate">{p.name}</span>
            <span className={cx("max-w-[50%] shrink-0 truncate text-xs", p.problem ? "text-warn" : "text-text-3")}>{p.problem ?? p.sub}</span>
          </button>
          <IconButton icon={X} label={`Unpin ${p.name}`} onClick={() => change(() => unpin(p))} />
        </div>
      ))}
      {toPin.map((p) => (
        <button key={p.record ? "record" : "table"} type="button" className={cx(ROW, "text-text-2")} onClick={() => change(() => pin(p))}>
          <PinIcon size={14} className="shrink-0 text-gold" /> <span className="truncate">{p.record ? `Pin ${p.name}` : `Pin this table: ${p.name}`}</span>
        </button>
      ))}
      {pins.length === 0 && toPin.length === 0 && <p className="px-2.5 py-1 text-xs text-text-2">Open a table or a record, then pin it here.</p>}
    </div>
  );
}
