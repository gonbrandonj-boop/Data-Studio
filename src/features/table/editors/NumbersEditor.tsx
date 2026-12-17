import { useEffect, useRef, useState } from "react";
import { cx } from "../../../components/ui/primitives";
import { checkNumber } from "../numbers";
import { FIELD, useEditorKeys, type EditorProps } from "./shared";

const parts = (t: string) => t.split(/[\s,]+/).filter(Boolean);

/** Fixed length: one input per slot (Tab walks them, leaving either end commits). Variable: one space-separated input. */
export function NumbersEditor(p: EditorProps) {
  const n = p.column.fixedLen;
  const first = p.replaceWith ?? p.initial;
  const [slots, setSlots] = useState<string[]>(() => {
    if (n === null) return [first];
    const v = p.replaceWith !== undefined ? [p.replaceWith] : parts(first);
    return Array.from({ length: n }, (_, i) => v[i] ?? "");
  });
  const box = useRef<HTMLDivElement>(null);
  const elem = /[a-z]+\d*/i.exec(p.column.ty)?.[0] ?? "";
  const text = () => (n === null ? (slots[0] ?? "") : slots.join(" ")).trim();
  const k = useEditorKeys(p, false, text(), box);
  const problems = slots.map((s) => (n === null ? parts(s).map((x) => checkNumber(elem, x)).find(Boolean) ?? null : checkNumber(elem, s)));
  const firstBad = problems.find((x) => x) ?? null;
  const blank = n !== null && slots.some((s) => s.trim() === "");
  const bad = firstBad !== null;
  useEffect(() => {
    const el = box.current?.querySelector("input");
    el?.focus();
    el?.setSelectionRange(el.value.length, el.value.length);
  }, []);
  return (
    <div className="relative h-[22px] w-full">
    <div
      ref={box}
      className={n === null ? "flex w-full gap-0.5" : "absolute -top-0.5 -left-0.5 z-20 flex w-max min-w-full gap-0.5 rounded-xs bg-bg-2 p-0.5"}
      onBlur={(e) => {
        if (!box.current?.contains(e.relatedTarget as Node | null)) bad || blank ? k.blurCancel(firstBad ?? `needs ${n} values`) : k.blurCommit(text());
      }}
    >
      {slots.map((s, i) => (
        <input
          key={i}
          aria-label={n === null ? `${p.column.key} values` : `${p.column.key} value ${i + 1} of ${n}`}
          aria-invalid={problems[i] !== null}
          className={cx(FIELD, "min-w-0 font-mono", n !== null && "w-11 text-center", problems[i] ? "border-err" : "border-gold/70")}
          value={s}
          onChange={(e) => setSlots(slots.map((x, j) => (j === i ? e.target.value : x)))}
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
          onKeyDown={(e) => {
            // Tab inside the row of slots is the browser's own; only the ends leave the editor.
            const inside = e.key === "Tab" && (e.shiftKey ? i > 0 : i < slots.length - 1);
            if (inside) return e.stopPropagation();
            k.onKey(e, text, bad || blank);
          }}
        />
      ))}
      {(firstBad || blank) && (
        <div role="alert" className="absolute top-full left-0 z-20 mt-0.5 rounded-xs border border-err/60 bg-bg-2 px-1.5 py-0.5 text-2xs whitespace-nowrap text-err">
          {firstBad ?? `needs ${n} values`}
        </div>
      )}
    </div>
    </div>
  );
}
