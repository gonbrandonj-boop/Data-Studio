// What the tables of the client in front say of its episode: the index tells Episode 8 from the rest and no more, so
// each table's own form is read (legacy/evidence.rs) and listed with the episodes it fits. Read only. It is read when
// the client's Properties opens and again on "Read again": a table changed since is not followed by itself.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/api";
import { episodesText, fitsShort, tableLeaf, type Evidence } from "../../lib/legacy/evidenceWords";
import { cx } from "../../components/ui/primitives";

export function ClientEvidence({ archiveId }: { archiveId: number }) {
  const [read, setRead] = useState<{ of: number; evidence?: Evidence; error?: string } | null>(null);
  const [again, setAgain] = useState(0);
  useEffect(() => {
    let live = true;
    invoke<Evidence>("legacy_client_evidence", { id: archiveId })
      .then((evidence) => live && setRead({ of: archiveId, evidence }))
      .catch((e) => live && setRead({ of: archiveId, error: errorMessage(e) }));
    return () => {
      live = false;
    };
  }, [archiveId, again]);
  const now = read?.of === archiveId ? read : null; // another client's answer is never shown under this one
  const e = now?.evidence;
  const short = e && fitsShort(e);
  return (
    <details className="mt-2 border-t border-line pt-2 text-xs text-text-2">
      <summary className="flex cursor-pointer items-center justify-between gap-2" title="Which episode this client's own tables are in the form of. The index cannot tell Episodes 4, 5 and 6 apart; the tables often can.">
        What its tables say
        <span className={cx("text-right", short?.sure ? "text-text-0" : "text-text-1")}>{now?.error ? "Not read" : short ? short.text : "Reading…"}</span>
      </summary>
      {now?.error && <p role="alert" className="mt-2 text-2xs leading-snug break-words text-err">{now.error}</p>}
      {e && (
        <div className="mt-2 flex flex-col gap-1.5" data-selectable>
          <p className="text-2xs leading-snug text-text-0">{e.conclusion}</p>
          <p className="text-2xs leading-snug">{e.index}</p>
          {e.tables.map((t) => (
            <div key={t.path}>
              <div className="flex items-baseline justify-between gap-2">
                <span className="font-mono text-2xs text-text-0" title={t.path}>{tableLeaf(t.path)}</span>
                <span className="shrink-0 text-2xs text-text-1">{episodesText(t.episodes)}</span>
              </div>
              <div className="text-2xs leading-snug">{t.form}{t.otherEnvelope && " (sealed in another way than that episode's client has it)"}</div>
            </div>
          ))}
          {e.silent.map((s) => (
            <div key={s.path}>
              <span className="font-mono text-2xs text-warn" title={s.path}>{tableLeaf(s.path)}</span>
              <div className="text-2xs leading-snug">Says nothing: {s.why}.</div>
            </div>
          ))}
          <p className="text-2xs leading-snug text-text-3">
            Read from each table's own bytes: the length of a row, the levels of a skill, whether the file is sealed. Unsaved edits in an open table are not looked at; changes kept in the change list are.{" "}
            <button type="button" className="underline hover:text-text-0" onClick={() => setAgain((n) => n + 1)}>Read again</button>
          </p>
        </div>
      )}
    </details>
  );
}
