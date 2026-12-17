// "Save the database…" of an open connection: all of it, or only what changed, as SQL scripts or a SQLite file. The
// databases are only read, and the studio runs no script. Loads in its own chunk.
import { useEffect, useRef, useState } from "react";
import { Save } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { dbApi, type DumpChanges, type Dumped, type DumpInfo, type DumpTarget } from "../../lib/legacy/dbApi";
import { useSetups, type Connection } from "../../lib/legacy/setupApi";
import { Button, WithReason, cx } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { CHOICE_ROW } from "./OperationUI";
import { connectionText } from "./setup";
import { DIALECT_LABEL, DIALECTS, openConnections, placeOf } from "./dbPairs";
import { changesText, DATABASE_FILE, differing, dumpName, FILES, firstTarget, LEFT_OUT, NO_AGAINST, otherSource, requestOf, savedText, WHATS, wholeText, wrongDialect, type What } from "./dbDumpWords";
import { refreshSetup, useDbWindow } from "./useDbWindow";

const LEGEND = "mb-1.5 text-sm font-medium text-text-0";

/** One choice: its name, and in words what it does. */
function Choice({ group, name, hint, title, checked, onChoose, className }: { group: string; name: string; hint?: string; title?: string; checked: boolean; onChoose: () => void; className?: string }) {
  return (
    <label className={cx(CHOICE_ROW, className)} title={title}>
      <input type="radio" name={`dump-${group}`} className="shrink-0" checked={checked} onChange={onChoose} />
      <span className="min-w-0">
        <span className="block truncate font-medium">{name}</span>
        {hint && <span className="block text-xs text-text-2">{hint}</span>}
      </span>
    </label>
  );
}

export default function DbDump({ archiveId, index: first, onClose }: { archiveId: number; /** The connection it opens on. */ index: number; onClose: () => void }) {
  const setup = useSetups((s) => s[archiveId]);
  // The connections themselves, not their places: one that closes must not become another database.
  const [connection] = useState(() => setup?.connections[first]);
  const index = connection ? placeOf(setup, connection) : -1;
  const others = openConnections(setup).filter((c) => c.index !== index);

  const [what, setWhat] = useState<What>("full");
  const [chosen, setChosen] = useState<"original" | Connection | null>(null);
  const [target, setTarget] = useState<DumpTarget>(firstTarget(connection?.engine));
  const [each, setEach] = useState(false);
  const [info, setInfo] = useState<DumpInfo | string | null>(null); // a string: why it was not read
  const [changes, setChanges] = useState<DumpChanges | string | null>(null);
  const [saved, setSaved] = useState<Dumped | null>(null);
  const [again, setAgain] = useState(0);
  const win = useDbWindow({ archiveId, index, connection, unsaved: null, again: () => setAgain((n) => n + 1), onClose });

  const known = info !== null && typeof info !== "string" ? info : null;
  const side = chosen ?? (known?.hasOriginal ? "original" : others[0]?.connection);
  const other = side === "original" ? undefined : others.find((c) => side && c.index === placeOf(setup, side));
  // A plain value, so the changes are read once per choice. Null: nothing to compare with, or not known yet.
  const against = info === null ? null : side === "original" ? "original" : (other?.index ?? null);
  // A comparison begins after the stop of the one before it, which would end it too.
  const stopped = useRef(Promise.resolve());
  const stop = () => void (stopped.current = dbApi.dumpStop(archiveId, index).catch(() => refreshSetup(archiveId)));
  const request = requestOf(what, against === null ? null : against === "original" ? { kind: "original" } : { kind: "connection", index: against }, target, connection?.engine, each);

  useEffect(() => {
    let live = true;
    setInfo(null);
    dbApi.dumpInfo(archiveId, index).then(
      (i) => live && setInfo(i),
      (e: unknown) => live && (setInfo(errorMessage(e)), void refreshSetup(archiveId)),
    );
    return () => void (live = false);
  }, [archiveId, index, again]);
  useEffect(() => {
    setChanges(null);
    if (what !== "changes" || against === null) return;
    let live = true;
    let runs = true;
    void stopped.current
      .then(() => (live ? dbApi.dumpChanges(archiveId, index, against === "original" ? { kind: "original" } : { kind: "connection", index: against }) : null))
      .then(
        (c) => live && setChanges(c),
        (e: unknown) => live && (setChanges(errorMessage(e)), void refreshSetup(archiveId)),
      )
      .finally(() => void (runs = false));
    return () => {
      live = false;
      if (runs) stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `stop` is of these same values
  }, [archiveId, index, what, against, again]);

  const save = async () => {
    const name = dumpName(known?.database ?? connection?.database ?? "", request, new Date());
    const path = request.each
      ? await api.pickFolder("Choose where the new folder goes")
      : await api.saveFile("Save the database", name, [request.target === "database" ? "db" : "sql"], request.target === "database" ? "SQLite database" : "SQL script");
    if (!path) return;
    await stopped.current;
    const done = await win.step("Saving the database. A large one takes a while…", () => dbApi.dump(archiveId, index, request, path), { save: true });
    if (done) setSaved(done);
  };

  const found = typeof changes === "string" ? null : changes;
  const tables = differing(found?.tables ?? []);
  const problem = [typeof info === "string" && info, what === "changes" && typeof changes === "string" && changes, win.problem].filter(Boolean).join("\n");
  const changesWhy = against === null ? (info === null ? "Reading the database…" : "Choose what to compare with first") : changes === null ? "Comparing…" : !found ? "The two could not be compared" : tables.length ? null : "Nothing changed";
  const why = win.busy ?? win.closed ?? (what === "changes" ? changesWhy : null);
  const whole = wholeText(tables);
  const wrong = what === "changes" ? wrongDialect(other?.connection, request.target) : null;
  const source = connection?.engine === "sqlite" && known && (what === "full" || against === "original") ? otherSource(known.engine, what, request.target) : null;

  return win.frame(
    <Modal
      title="Save the database"
      width={720}
      onClose={win.close}
      footer={
        <>
          {win.busy ? (
            <FooterNote tone="text-text-1">{win.busy}</FooterNote>
          ) : (
            !saved && problem && <FooterNote alert tone="text-err">{problem}</FooterNote>
          )}
          {win.busy ? (
            <Button tone="ghost" onClick={stop}>Cancel</Button>
          ) : (
            <Button tone={saved ? "default" : "ghost"} onClick={win.close}>Close</Button>
          )}
          {!saved && (
            <WithReason reason={why}>
              <Button tone="primary" icon={Save} disabled={why !== null} onClick={() => void save()}>{request.each ? "Choose a folder…" : "Save as…"}</Button>
            </WithReason>
          )}
        </>
      }
    >
      {saved ? (
        <div role="status" className="flex flex-col gap-2 text-sm text-text-1">
          <p className="font-medium text-text-0">{savedText(saved, request.what)}</p>
          {saved.files > 0 && <p className="font-mono text-xs break-all text-text-0" data-selectable>{saved.path}</p>}
          {saved.files > 0 && <p>{request.target === "database" ? "To open it here, choose Add… under Databases, then SQLite." : "Nothing was sent to a database."}</p>}
          {saved.notes.map((n) => <p key={n} className="text-xs break-words text-warn">{n}</p>)}
        </div>
      ) : (
        <div className="flex flex-col gap-4 text-sm text-text-1">
          {connection && <p className="truncate" title={connectionText(connection)}><span className="text-text-0">{connectionText(connection)}</span>{known && `: ${known.tables.length.toLocaleString("en-US")} table${known.tables.length === 1 ? "" : "s"}`}</p>}
          {win.note}
          <fieldset disabled={!!win.busy}>
            <legend className={LEGEND}>What</legend>
            <div className="grid grid-cols-2 gap-2">
              {WHATS.map(([key, name, hint]) => <Choice key={key} group="what" name={name} hint={hint} checked={what === key} onChoose={() => setWhat(key)} />)}
            </div>
          </fieldset>
          {what === "changes" && info !== null && (
            <fieldset disabled={!!win.busy} className="min-w-0">
              <legend className={LEGEND}>Compared with</legend>
              <div className="flex flex-col gap-2">
                {known?.hasOriginal && <Choice group="against" name="This file as it was first saved" hint="The script brings what you changed since then to the server it came from." checked={against === "original"} onChoose={() => setChosen("original")} />}
                {others.map((c) => (
                  <Choice key={c.index} group="against" name={connectionText(c.connection)} title={connectionText(c.connection)} hint="The script makes this database the same as the one you save." checked={against === c.index} onChoose={() => setChosen(c.connection)} />
                ))}
                {!known?.hasOriginal && !others.length && <p>{NO_AGAINST}</p>}
              </div>
            </fieldset>
          )}
          {what === "changes" && (
            <div role="status" className="flex flex-col gap-2">
              {changes === null && (info === null || against !== null) && <p>{info === null ? "Reading the database…" : "Comparing every row. A large database takes a while…"}</p>}
              {found && <p className="font-medium text-text-0">{changesText(found.tables)}</p>}
              {whole && <p className="rounded-sm border border-warn/40 bg-warn/5 px-3 py-2 break-words text-warn">{whole}</p>}
              {found?.notes.map((n) => <p key={n} className="text-xs break-words text-warn">{n}</p>)}
            </div>
          )}
          {what === "changes" && tables.length > 0 && (
            <div className="max-h-[30vh] shrink-0 overflow-auto rounded-sm border border-line">
              <table className="w-full border-collapse text-xs tabular" aria-label="What changed in each table">
                <thead className="sticky top-0 bg-bg-1 text-left text-text-1">
                  <tr>{["Table", "Changed", "Added", "Removed"].map((h, n) => <th key={h} className={cx("px-3 py-2 font-medium", n > 0 && "w-24 text-right")}>{h}</th>)}</tr>
                </thead>
                <tbody>
                  {tables.map((t) => (
                    <tr key={t.table} className="border-t border-line text-text-0">
                      <td className="px-3 py-1.5"><span className="font-mono break-all">{t.table}</span>{t.whole && <span className="ml-2 text-warn">emptied and filled again</span>}</td>
                      {[t.changed, t.added, t.removed].map((v, n) => <td key={n} className="px-3 py-1.5 text-right">{v.toLocaleString("en-US")}</td>)}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <fieldset disabled={!!win.busy}>
            <legend className={LEGEND}>As</legend>
            <div className="grid grid-cols-3 gap-2">
              {DIALECTS.map((d) => <Choice key={d} group="as" name={`${DIALECT_LABEL[d]} script`} checked={request.target === d} onChoose={() => setTarget(d)} />)}
              {what === "full" && <Choice group="as" name="Database file" hint={DATABASE_FILE} checked={request.target === "database"} onChoose={() => setTarget("database")} className="col-span-3" />}
            </div>
            {(wrong ?? source) && <p role="status" className="mt-2 text-xs text-warn">{wrong ?? source}</p>}
          </fieldset>
          {request.target !== "database" && (
            <fieldset disabled={!!win.busy}>
              <legend className={LEGEND}>Files</legend>
              <div className="grid grid-cols-2 gap-2">
                {FILES.map(([key, name, hint]) => <Choice key={name} group="files" name={name} hint={hint} checked={request.each === key} onChoose={() => setEach(key)} />)}
              </div>
            </fieldset>
          )}
          <p className="text-xs text-text-2">{LEFT_OUT}</p>
        </div>
      )}
    </Modal>,
  );
}
