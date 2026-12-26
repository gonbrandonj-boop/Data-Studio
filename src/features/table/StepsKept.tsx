// The table's crash journal, where it has something to say: edits a studio that stopped left of this table, and edits
// that cannot be kept right now. Nothing is shown while all is well.
import { useEffect, useState } from "react";
import { History, Keyboard, TriangleAlert } from "lucide-react";
import { Button } from "../../components/ui/primitives";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type TableInfo, type TableState } from "../../lib/api";
import { backWords, dropWords, foundWords, KEPT_CHANGED, placeWords, WITHOUT_TITLE, type StepsBack, type StepsFound, type TypedFound } from "./keptSteps";
import type { Run } from "./useChange";
import { goTo } from "../drawer/rules";
import { useApp } from "../../stores/app";

// Whose table an open cell editor's text is: the table tab says it as it renders, before the editor is on the page.
export { typingIn } from "./typedSend";

const stepsApi = {
  found: (tableId: number) => invoke<StepsFound[]>("table_journal_found", { tableId }),
  recover: (tableId: number, file: string, withoutUnsure = false) => invoke<StepsBack>("table_journal_recover", { tableId, file, withoutUnsure }),
  drop: (tableId: number, file: string) => invoke<void>("table_journal_drop", { tableId, file }),
  retry: (tableId: number) => invoke<TableState>("table_journal_retry", { tableId }),
  typed: (tableId: number) => invoke<TypedFound[]>("table_typed_found", { tableId }),
  dropTyped: (tableId: number, file: string) => invoke<void>("table_typed_drop", { tableId, file }),
};

const when = (ms: number) => new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

export function StepsKept(p: {
  info: TableInfo;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string, sticky?: boolean) => void;
  /** Opens Save a copy: the way out when the steps cannot be kept. */
  saveCopy: () => void;
}) {
  const { info, run, toast } = p;
  const [found, setFound] = useState<StepsFound[]>([]);
  const [typed, setTyped] = useState<TypedFound[]>([]);
  const [asking, setAsking] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const trouble = info.state.stepsTrouble ?? null;

  useEffect(() => {
    let live = true;
    // A studio without journals (a table of a file, the browser preview) has none to offer.
    stepsApi.found(info.tableId).then((f) => live && setFound(f), () => live && setFound([]));
    stepsApi.typed(info.tableId).then((t) => live && setTyped(t), () => live && setTyped([]));
    return () => { live = false; };
  }, [info.tableId]);

  const again = () => Promise.all([
    stepsApi.found(info.tableId).then(setFound, () => setFound([])),
    stepsApi.typed(info.tableId).then(setTyped, () => setTyped([])),
  ]);
  const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast("ok", "Copied"), (e: unknown) => toast("error", errorMessage(e), true));
  const act = async (work: () => Promise<void>) => {
    setBusy(true);
    try { await work(); } catch (e) { toast("error", errorMessage(e), true); } finally { setBusy(false); setAsking(null); void again(); window.dispatchEvent(new Event(KEPT_CHANGED)); }
  };
  const bringBack = (f: StepsFound, withoutUnsure = false) => act(async () => {
    await run(async () => {
      const back = await stepsApi.recover(info.tableId, f.file, withoutUnsure);
      const said = backWords(back);
      toast(said.tone, said.text, said.tone === "warn");
      return back.state;
    });
  });
  const giveUp = (f: StepsFound) => act(() => stepsApi.drop(info.tableId, f.file));
  const dropTyped = (t: TypedFound) => act(() => stepsApi.dropTyped(info.tableId, t.file));
  const retry = () => act(async () => { await run(() => stepsApi.retry(info.tableId)); });

  if (!trouble && found.length === 0 && typed.length === 0) return null;
  return (
    <div className="flex shrink-0 flex-col border-b border-border">
      {trouble && (
        <div role="alert" className="flex items-start gap-2 bg-warn/10 px-3 py-2 text-sm">
          <TriangleAlert size={15} className="mt-0.5 shrink-0 text-warn" aria-hidden />
          <p className="min-w-0 flex-1 break-words">{trouble}</p>
          <Button disabled={busy} onClick={() => void retry()}>Try again</Button>
          <Button tone="ghost" onClick={p.saveCopy}>Save a copy…</Button>
        </div>
      )}
      {found.map((f) => (
        <div key={f.file} role="status" className="flex items-start gap-2 bg-info/10 px-3 py-2 text-sm">
          <History size={15} className="mt-0.5 shrink-0 text-info" aria-hidden />
          <p className="min-w-0 flex-1 break-words">{asking === f.file ? dropWords(f) : foundWords(f, when(f.at))}</p>
          {asking === f.file ? (
            <>
              <Button disabled={busy} onClick={() => void giveUp(f)}>Give up</Button>
              <Button tone="ghost" disabled={busy} onClick={() => setAsking(null)}>Keep</Button>
            </>
          ) : (
            <>
              {f.fits && <Button disabled={busy || !info.editable} title={info.state.dirty ? "Edits are brought back onto the table as it was opened: this needs a table with nothing unsaved" : undefined} onClick={() => void bringBack(f)}>Bring back</Button>}
              {f.fits && f.unsure && <Button tone="ghost" disabled={busy || !info.editable || info.state.dirty} title={WITHOUT_TITLE} onClick={() => void bringBack(f, true)}>Bring back without it</Button>}
              <Button tone="ghost" disabled={busy} onClick={() => setAsking(f.file)}>Give up…</Button>
            </>
          )}
        </div>
      ))}
      {typed.map((t) => (
        // The sentence and what is done with the whole of it on one line; under it a line to each text, its own
        // buttons at the same right edge.
        <div key={t.file} role="status" className="flex flex-col bg-info/10 px-3 py-1 text-sm">
          <div className="flex min-h-7 items-center gap-2">
            <Keyboard size={15} className="shrink-0 text-info" aria-hidden />
            <p className="min-w-0 flex-1">{asking === t.file ? "Remove this typed text? It cannot be brought back afterwards." : `Typed and not entered when the studio stopped on ${when(t.at)}. It is not in the table: copy what you want to keep.`}</p>
            {asking === t.file ? (
              <>
                <Button disabled={busy} onClick={() => void dropTyped(t)}>Remove</Button>
                <Button tone="ghost" disabled={busy} onClick={() => setAsking(null)}>Keep</Button>
              </>
            ) : (
              <Button tone="ghost" disabled={busy} onClick={() => setAsking(t.file)}>Remove…</Button>
            )}
          </div>
          <ul className="flex flex-col pl-[23px]">
            {t.typed.map((one, i) => (
              <li key={i} className="flex min-h-7 items-center gap-2">
                <span className="shrink-0 text-text-2">{placeWords(one.path)}</span>
                <span className="min-w-0 flex-1 font-mono break-words whitespace-pre-wrap">{one.text}</span>
                {goTo(one.path, () => true) && (
                  <Button tone="ghost" aria-label={`Show ${placeWords(one.path)} in the table`} title="Selects that place in the table as it is now" onClick={() => useApp.getState().focusTable(info.tableId, goTo(one.path, () => true))}>Show</Button>
                )}
                <Button tone="ghost" aria-label={`Copy the text typed in ${placeWords(one.path)}`} onClick={() => void copy(one.text)}>Copy</Button>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}
