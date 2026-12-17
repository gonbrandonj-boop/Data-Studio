import { useEffect, useRef, useState } from "react";
import { cx } from "../../../components/ui/primitives";
import { checkNumber } from "../numbers";
import { FIELD, useEditorKeys, type EditorProps } from "./shared";

export function NumberEditor(p: EditorProps) {
  const [value, setValue] = useState(p.replaceWith ?? p.initial);
  const ref = useRef<HTMLInputElement>(null);
  const k = useEditorKeys(p, false, value, ref);
  useEffect(() => {
    const el = ref.current;
    el?.focus();
    el?.setSelectionRange(el.value.length, el.value.length);
  }, []);
  const problem = checkNumber(p.column.ty, value);
  return (
    <div className="relative w-full">
      <input
        ref={ref}
        aria-label={`${p.column.key} value`}
        aria-invalid={problem !== null}
        className={cx(FIELD, "font-mono", problem ? "border-err" : "border-gold/70")}
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onClick={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => k.onKey(e, () => value, problem !== null)}
        onBlur={() => (problem ? k.blurCancel(problem) : k.blurCommit(value))}
      />
      {problem && (
        <div role="alert" className="absolute top-full left-0 z-20 mt-0.5 rounded-xs border border-err/60 bg-bg-2 px-1.5 py-0.5 text-2xs whitespace-nowrap text-err">
          {problem}
        </div>
      )}
    </div>
  );
}
