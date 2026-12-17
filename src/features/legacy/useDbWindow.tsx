// What the windows on the old server's database share (DbSync, MobEditor, SkillEditor): one call at a time, a save that
// cannot be left before its answer, a question before typed values go, the Writing switch, and a connection that closed
// connected again in place, so what was typed stays.
import { Suspense, useEffect, useRef, useState, type ReactNode } from "react";
import { errorMessage } from "../../lib/api";
import { dbApi } from "../../lib/legacy/dbApi";
import { setupApi, useSetups, type Connection } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { closedWhy, closing } from "./dbPairs";
import { DbConnect } from "./route";

const WRITING_NOTE =
  "Writing lets a table's Save into the database run, each one shown statement by statement and asked first. It is never kept: each Connect starts read only.";

/** The connections as they are now: a call that failed may have found one closed. */
export const refreshSetup = (archiveId: number): Promise<void> => setupApi.get(archiveId).then((s) => useSetups.setState({ [archiveId]: s }), () => undefined);

export function WritingSwitch({ archiveId, index, connection, disabled }: { archiveId: number; index: number; connection: Connection; disabled?: boolean }) {
  const writing = async (on: boolean) => {
    const { toast } = useApp.getState();
    try {
      useSetups.setState({ [archiveId]: await dbApi.writing(archiveId, index, on) });
      toast(on ? "warn" : "info", on ? `Writing is on for ${connection.database} until it is switched off or disconnected` : `${connection.database} is read only again`);
    } catch (e) {
      toast("error", `Writing was not switched: ${errorMessage(e)}`, "message");
      await refreshSetup(archiveId);
    }
  };
  return (
    <label className="flex shrink-0 items-center gap-1.5 text-xs text-text-0" title={WRITING_NOTE}>
      <input type="checkbox" className="accent-gold" checked={connection.state === "writing"} disabled={disabled} onChange={(e) => void writing(e.target.checked)} />
      Writing
    </label>
  );
}

/** `index`: the place of the window's `connection` now; `unsaved`: what closing would lose, or null; `again`: reads the
 *  database's values again once the connection is back, keeping what was typed. */
export function useDbWindow({ archiveId, index, connection, unsaved, again, onClose }: { archiveId: number; index: number; connection: Connection | undefined; unsaved: string | null; again: () => void; onClose: () => void }) {
  const setup = useSetups((s) => s[archiveId]);
  const now = setup?.connections[index];
  const closed = closedWhy(setup, connection);
  const [connecting, setConnecting] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const away = useApp((s) => s.confirm !== null) || connecting;
  const here = useRef(false);
  useEffect(() => ((here.current = true), () => void (here.current = false)), []);

  /** One call at a time; its words show while it runs, its refusal after. `keep`: the last refusal stays to be read. */
  const step = async <T,>(words: string, call: () => Promise<T>, { save = false, keep = false } = {}): Promise<T | undefined> => {
    setBusy(words);
    setSaving(save);
    if (!keep) setProblem(null);
    try {
      return await call();
    } catch (e) {
      const said = errorMessage(e);
      setProblem((was) => (keep && was ? `${was}\n${said}` : said));
      if (save && !here.current) useApp.getState().toast("error", said, "message"); // its window is gone all the same
      await refreshSetup(archiveId);
      return undefined;
    } finally {
      setBusy(null);
      setSaving(false);
    }
  };

  const last = useRef({ index, closed });
  useEffect(() => {
    const back = last.current.index === index && last.current.closed && !closed;
    last.current = { index, closed };
    if (back) again();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once as the connection comes back
  }, [index, closed]);

  const close = () => {
    const does = closing({ saving, away, unsaved });
    if (does === "close") onClose();
    if (does === "ask") useApp.getState().askConfirm({ title: "Close and discard what is not saved?", text: unsaved!, yes: "Discard and close", onYes: onClose });
  };
  return {
    closed,
    state: now?.state,
    busy,
    problem,
    step,
    close,
    writing: now && !closed && <WritingSwitch archiveId={archiveId} index={index} connection={now} disabled={!!busy} />,
    note: closed && (
      <p role="alert" className="flex items-center gap-2 text-warn">
        <span className="min-w-0 flex-1">{closed}.</span>
        <Button onClick={() => setConnecting(true)} disabled={!!busy}>Connect…</Button>
      </p>
    ),
    /** The window, out of sight but whole while a question or the connect dialog has the screen and the keys. */
    frame: (window: ReactNode) => (
      <>
        <div className={away ? "hidden" : "contents"}>{window}</div>
        {connecting && (
          <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the connection" />}>
            <DbConnect archiveId={archiveId} of={connection} saved onClose={() => setConnecting(false)} />
          </Suspense>
        )}
      </>
    ),
  };
}
