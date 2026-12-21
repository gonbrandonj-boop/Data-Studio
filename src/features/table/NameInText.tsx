import { useEffect, useRef, useState } from "react";
import { errorMessage, type Step } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { Button, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { FOLD } from "../legacy/OperationUI";
import { ChangeSample } from "./ChangeSample";
import { example, nameApi, pattern as used, type NamePlan } from "./namePattern";
import { sameRows } from "./batchMany";
import { namesChanged } from "./ownNames";
import type { Run } from "./useChange";
import { mustSee, type Seen } from "./seen";

/** Puts each selected item's enchant material's name at the end of its description; what would change is shown first. */
export default function NameInText({ count, busy, tableId, path, rowIndexes, seen, run, toast, onClose }: {
  count: number;
  busy: boolean;
  tableId: number;
  path: Step[];
  rowIndexes: (at?: Seen) => Promise<number[]>;
  /** The read of the table the rows shown are of (`useGrid`). */
  seen: () => Seen | undefined;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  onClose: () => void;
}) {
  const [pattern, setPattern] = useState(used.last);
  const [shown, setShown] = useState<{ pattern: string; said: NamePlan | string; rows?: number[] } | null>(null);
  const [again, setAgain] = useState(0);
  const latest = useRef(0);
  useEffect(() => {
    const id = ++latest.current;
    const timer = setTimeout(() => {
      const show = (said: NamePlan | string, rows?: number[]) => id === latest.current && setShown({ pattern, said, rows });
      rowIndexes().then(async (rows) => show(await nameApi.plan(tableId, path, rows, pattern), rows)).catch((e) => (namesChanged(e), show(errorMessage(e))));
    }, 200);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pattern, again]);
  useEffect(() => () => void latest.current++, []);
  const said = shown?.pattern === pattern ? shown.said : null;
  const plan = typeof said === "object" ? said : null;
  const apply = async () => {
    const ok = await run(async () => {
      // Named and changed on one read of the table: Rust refuses both once other rows may be at those places.
      const at = mustSee(seen());
      const r = await nameApi.write(tableId, path, sameRows(shown?.rows ?? [], await rowIndexes(at)), pattern, at);
      used.last = pattern;
      toast("ok", `Changed ${formatCount(r.value)} descriptions (one undo step)`);
      return r.state;
    });
    if (ok) onClose();
    else setAgain((n) => n + 1);
  };
  return (
    <Modal
      title={`Enchant material names, ${formatCount(count)} ${count === 1 ? "item" : "items"}`}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={busy || !plan?.changes} onClick={() => void apply()}>Apply</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        <label className="flex flex-col gap-1">
          <span className="text-text-2">Added on a new line at the end of the description; {"{name}"} is the material's name, {"{c5}…{/c}"} its color. Start with a space to stay on the same line.</span>
          <TextInput value={pattern} onChange={(e) => setPattern(e.target.value)} autoFocus />
        </label>
        <p className="rounded-sm border border-line bg-bg-1 px-3 py-2 whitespace-pre-wrap text-text-1">Example:{"\n"}{example(pattern)}</p>
        {typeof said === "string" && <p className="text-err" role="alert">{said}</p>}
        {typeof said !== "string" && (
          <p className="text-text-1" aria-live="polite">{plan ? `${formatCount(plan.changes)} of ${formatCount(plan.rows)} descriptions change.` : "Reading what would change…"}</p>
        )}
        {!!plan?.changes && <ChangeSample sample={plan.sample} />}
        {plan?.skipped.map((s) => (
          <details key={s.reason} className={`${FOLD} text-text-1`}>
            <summary className="cursor-pointer">{s.reason}: {formatCount(s.count)}</summary>
            <p className="mt-1 max-h-24 overflow-auto font-mono text-text-2" tabIndex={0}>{s.items.join(", ")}{s.count > s.items.length && ` and ${formatCount(s.count - s.items.length)} more`}</p>
          </details>
        ))}
      </div>
    </Modal>
  );
}
