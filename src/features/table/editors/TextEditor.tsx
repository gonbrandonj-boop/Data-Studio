import { useEffect, useRef, useState } from "react";
import { FIELD, useEditorKeys, type EditorProps } from "./shared";

/** One line, or a text area for long text (`multiline`); Shift+Enter turns the line into one with a break at the caret. */
export function TextEditor(p: EditorProps) {
  const [value, setValue] = useState(p.replaceWith ?? p.initial);
  const [multi, setMulti] = useState(!!p.multiline || value.includes("\n"));
  const ref = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const k = useEditorKeys(p, true, value, ref);
  useEffect(() => {
    const el = ref.current;
    el?.focus();
    el?.setSelectionRange(el.value.length, el.value.length);
  }, [multi]);
  const props = {
    ref,
    "aria-label": `${p.column.key} value`,
    value,
    onChange: (e: { target: { value: string } }) => setValue(e.target.value),
    onClick: (e: React.MouseEvent) => e.stopPropagation(),
    onDoubleClick: (e: React.MouseEvent) => e.stopPropagation(),
    onKeyDown: (e: React.KeyboardEvent<HTMLInputElement & HTMLTextAreaElement>) => {
      const el = e.currentTarget;
      k.onKey(e, () => value, false, () => {
        const at = el.selectionStart ?? value.length;
        setValue(value.slice(0, at) + "\n" + value.slice(el.selectionEnd ?? at));
        setMulti(true);
      });
    },
    onBlur: () => k.blurCommit(value),
  };
  return multi ? (
    <div className="relative h-[22px] w-full">
      <textarea {...props} className={`${FIELD} absolute top-0 left-0 z-20 min-h-24 min-w-[220px] resize-none border-gold/70 py-0.5 font-sans`} />
    </div>
  ) : (
    <input {...props} className={`${FIELD} border-gold/70 font-sans`} />
  );
}
