// "New row" and "Create new …" of a list whose rows have a number, a code or their place but no form of their own (sets,
// products, quests, the server's tables): the one it gets, or one chosen, then the row (session/numbers.rs). Loaded when the
// button is pressed.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, errorMessage, type NextNumber, type Step } from "../../lib/api";
import { Button } from "../../components/ui/primitives";
import { keepInside } from "./common";
import { codeWhy, numberHint, numberLabel, numberWhy } from "./newRowWords.ts";
import { RowNumber } from "./RowNumber";

/** `near`: the selected row; `at`: where the new one goes (null: the end), for the number shown and the row alike.
 *  `onCreate`: the number chosen, none for the next free one. */
export default function NewNumber({ tableId, path, words, near, at, onCreate, onClose }: { tableId: number; path: Step[]; words: string; near: number | null; at: number | null; onCreate: (key?: string) => void; onClose: () => void }) {
  const panel = useRef<HTMLFormElement>(null);
  useLayoutEffect(() => keepInside(panel.current));
  const close = useRef(onClose);
  close.current = onClose;
  const [next, setNext] = useState<NextNumber | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [value, setValue] = useState<string | null>(null);
  useEffect(() => {
    const down = (e: MouseEvent) => {
      if (!panel.current?.parentElement?.contains(e.target as Node)) close.current();
    };
    document.addEventListener("mousedown", down);
    panel.current?.focus(); // Escape closes it from the start, and when there is no number
    let live = true;
    api.tableNextNumber(tableId, path, at).then(
      (n) => live && (setNext(n), n.id === "" && setValue("")),
      (e) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
      document.removeEventListener("mousedown", down);
    };
    // The list and the row are those the form was opened on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tableId]);
  const why = next && value !== null ? (next.code ? codeWhy(value, next.most, next.taken) : numberWhy(value, next.least, next.most, next.taken)) : null;
  const cancel = () => {
    const button = panel.current?.parentElement?.querySelector("button");
    onClose();
    button?.focus();
  };
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!next || why) return;
    onCreate(value === null ? undefined : value.trim());
    cancel();
  };
  return (
    <form
      ref={panel}
      role="dialog"
      aria-label={words}
      tabIndex={-1}
      onSubmit={submit}
      onKeyDown={(e) => e.key === "Escape" && cancel()}
      className="absolute top-full right-0 z-30 mt-1 flex w-72 flex-col gap-2 rounded-md border border-line-strong bg-bg-2 p-3 text-xs text-text-0 float-shadow focus:outline-none"
    >
      <p className="text-sm text-text-0">{words}</p>
      {next && <RowNumber label={numberLabel(next.field)} next={next.id || null} value={value} onChange={setValue} least={next.least} most={next.most} why={why} hint={numberHint(next, near)} code={next.code} place={next.place} />}
      {!next && !error && <p className="text-2xs text-text-2">Looking for a free number…</p>}
      {error && <p className="text-2xs text-err">{error}</p>}
      <div className="flex justify-end gap-2">
        <Button tone="ghost" type="button" onClick={cancel}>
          Cancel
        </Button>
        <Button key={next ? "ready" : "wait"} autoFocus={next !== null && next.id !== ""} tone="primary" type="submit" disabled={!next || why !== null}>
          Create
        </Button>
      </div>
    </form>
  );
}
