// A drop grade's own name and color where a grade is shown, and the fields that set them (gradeMarks.ts).
import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { changedOf, markWords, type GradeMark } from "./gradeBags";
import { saveMark } from "./gradeMarks";

export function GradeName({ mark }: { mark: GradeMark }) {
  const words = markWords(mark);
  if (!words && !mark.note) return null;
  return (
    <span className="inline-flex min-w-0 max-w-full items-center gap-1 align-bottom" title={[words, mark.note].filter(Boolean).join("\n")}>
      {mark.color && <span aria-hidden="true" className="h-2.5 w-2.5 shrink-0 rounded-full border border-line" style={{ background: mark.color }} />}
      {words && <span className="truncate">{words}</span>}
      {mark.note && <span className="min-w-0 shrink-[3] truncate text-xs text-text-2">“{mark.note}”</span>}
    </span>
  );
}

/** The fields of one grade; give it the grade as its key. What is typed is saved when the field is left, and when this goes. */
export function GradeMarkFields({ archiveId, grade, saved, readOnly }: { archiveId: number; grade: number; saved: GradeMark; readOnly: string | null }) {
  const [typed, setTyped] = useState<Partial<GradeMark>>({});
  const mark = { ...saved, ...typed };
  const save = (all: Partial<GradeMark> = typed) => {
    const changed = changedOf(saved, all);
    setTyped((now) => changedOf(saved, now)); // what is saved already no longer hides a later change of it
    if (Object.keys(changed).length === 0) return;
    const sent = Object.entries(changed);
    saveMark(archiveId, grade, changed).then(
      () => setTyped((now) => Object.fromEntries(Object.entries(now).filter(([k, v]) => v !== changed[k as keyof GradeMark]))),
      (e: unknown) => useApp.getState().toast("error", `Grade ${grade}: ${errorMessage(e)}. Not saved: ${sent.map(([k, v]) => `${k} "${v}"`).join(", ")}`, true),
    );
  };
  const last = useRef(save);
  last.current = save;
  useEffect(() => () => last.current(), []);
  const set = (part: Partial<GradeMark>) => setTyped((t) => ({ ...t, ...part }));
  if (readOnly) return <p className="text-xs text-text-2">{readOnly}</p>;
  return (
    <div className="flex flex-wrap items-center gap-2" onBlur={() => save()}>
      <TextInput aria-label="Your name for it" placeholder="Your name for it" maxLength={60} className="w-44" value={mark.name} onChange={(e) => set({ name: e.target.value })} onKeyDown={(e) => e.key === "Enter" && save()} />
      <TextInput aria-label="Tier" placeholder="Tier" maxLength={20} className="w-20" value={mark.tier} onChange={(e) => set({ tier: e.target.value })} onKeyDown={(e) => e.key === "Enter" && save()} />
      <span className="relative">
        <input type="color" aria-label={mark.color ? "Color" : "Color, none chosen"} title="Color" className="block h-7 w-16 rounded-sm border border-line bg-bg-0" value={mark.color || "#888888"} onChange={(e) => set({ color: e.target.value })} />
        {!mark.color && <span aria-hidden="true" className="pointer-events-none absolute inset-0.5 flex items-center justify-center rounded-sm bg-bg-0 text-xs text-text-2">Color…</span>}
      </span>
      {mark.color && <Button tone="ghost" onClick={() => (set({ color: "" }), save({ ...typed, color: "" }))}>No color</Button>}
      <textarea aria-label="Note" placeholder="Note" maxLength={1000} rows={1} className="min-h-7 min-w-32 flex-1 resize-y rounded-sm border border-line-strong bg-[var(--well)] px-2 py-1 text-xs text-text-0" value={mark.note} onChange={(e) => set({ note: e.target.value })} />
    </div>
  );
}
