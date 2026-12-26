// The scene linked to a row of a client: what the game gets of it takes the place of the mesh the row's list record
// names, as one change of that client's change list. The row is the one selected in an open table. Everything the
// link would touch is looked at and shown before anything changes (src-tauri legacy/scene_link.rs).

import { useState } from "react";
import { errorMessage, type Step } from "../../../lib/api";
import { keepChanges, useChanges } from "../../../lib/legacy/editApi";
import { sceneApi, type LinkTo, type SceneLinked, type SceneView } from "../../../lib/legacy/sceneApi";
import { useApp } from "../../../stores/app";
import { Button, cx } from "../../../components/ui/primitives";
import { Section } from "./ObjectPanel";
import { linkFileWords, linkHeld, linkRows, type LinkRow } from "./sceneRules";

const CARD = "rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5";

interface Props {
  view: SceneView;
  busy: boolean;
  say: (why: string) => void;
}

/** What a look was asked of: another scene revision, row, mesh or picture choice makes it stale. */
const askedKey = (revision: number, row: LinkRow, part: number | null, picture: boolean) => `${revision}/${row.tableId}/${JSON.stringify(row.list)}/${row.row}/${part}/${picture}`;

export function LinkPart({ view, busy, say }: Props) {
  const tables = useApp((s) => s.tables);
  const kept = useApp((s) => s.rowKept);
  const revision = useApp((s) => s.tablesRevision);
  const archives = useApp((s) => s.archives);
  const toast = useApp((s) => s.toast);
  const { rows, old } = linkRows(tables, kept, archives, revision);
  const [chosen, setChosen] = useState<number | null>(null);
  const [part, setPart] = useState<number | null>(null);
  const [picture, setPicture] = useState(true);
  const [looked, setLooked] = useState<{ key: string; link: SceneLinked } | null>(null);
  const [working, setWorking] = useState(false);
  const row = rows.find((r) => r.tableId === chosen) ?? (rows.length === 1 ? rows[0] : undefined);
  const key = row ? askedKey(view.revision, row, part, picture) : "";
  const stale = !!looked && looked.key !== key;

  const ask = async (to: LinkRow, mesh: number | null, base: string | null) => {
    const seen = useChanges.getState()[to.archiveId]?.indexSha256 ?? useApp.getState().archives[to.archiveId]?.client?.indexSha256;
    if (!seen) throw new Error("That client is not open any more.");
    const link: LinkTo = { tableId: to.tableId, list: to.list as Step[], row: to.row, part: mesh, picture };
    return sceneApi.link(view.docId, link, seen, base);
  };
  const look = (to: LinkRow, mesh: number | null) => {
    setWorking(true);
    ask(to, mesh, null)
      .then((link) => setLooked({ key: askedKey(view.revision, to, mesh, picture), link }), (e) => {
        setLooked(null);
        say(errorMessage(e));
      })
      .finally(() => setWorking(false));
  };
  const make = async () => {
    if (!row || !looked) return;
    setWorking(true);
    try {
      const made = await ask(row, part, looked.link.base);
      if (made.changes) keepChanges(made.changes);
      setLooked(null);
      toast("ok", `Linked: ${made.files.length} ${made.files.length === 1 ? "file is" : "files are"} in the change list of ${made.client}. The client itself changes when that list is saved.`);
    } catch (e) {
      say(errorMessage(e));
    } finally {
      setWorking(false);
    }
  };
  const l = looked?.link;
  const held = linkHeld(l ?? null, stale);
  return (
    <Section title="In a client">
      <p className="text-2xs text-text-2">Links the scene to a row of an open client: a weapon or a shield, a monster, or a row of the client's own .ITM or .MON. The file the game gets takes the place of the mesh the row's list record names. Nothing changes until you have looked at it and pressed Link.</p>
      {rows.length === 0 ? (
        <p data-link-none className="mt-1.5 text-2xs text-text-1">{old ? "A table changed since its row was selected, so the row is not offered: select it again there, then come back here." : "Select one row in an open table of a client, then come back here."}</p>
      ) : (
        <ul aria-label="Row to link to" className="mt-1.5 flex flex-col gap-0.5">
          {rows.map((r) => (
            <li key={r.tableId}>
              <label className="flex min-w-0 items-center gap-1.5 text-xs text-text-0">
                <input type="radio" name={`link-row-${view.docId}`} checked={row?.tableId === r.tableId} onChange={() => { setChosen(r.tableId); setPart(null); }} />
                <span className="min-w-0 truncate" title={r.words}>{r.words}</span>
              </label>
            </li>
          ))}
        </ul>
      )}
      <label className="mt-1.5 flex items-center gap-1.5 text-xs text-text-0">
        <input type="checkbox" checked={picture} onChange={(e) => setPicture(e.target.checked)} />
        Its picture too
      </label>
      {l && (
        <div aria-label="Link preview" data-link-preview className={cx("mt-1.5 text-2xs", CARD, stale && "opacity-60")}>
          {stale && <p className="mb-1 text-warn">The scene or the choice changed since this was looked at: look again.</p>}
          <p className="text-text-0">Client: <span data-link-client>{l.client}</span></p>
          <p className="text-text-0">List file: <span data-link-list>{l.list}</span>, record <span data-link-record>{l.record}</span></p>
          {l.parts.length > 1 && (
            <ul aria-label="Mesh of the record" className="mt-1 flex flex-col gap-0.5">
              {l.parts.map((p, at) => (
                <li key={`${at}:${p.mesh}`}>
                  <label className={cx("flex min-w-0 items-center gap-1.5", p.fits ? "text-text-0" : "text-text-3")}>
                    <input type="radio" name={`link-part-${view.docId}`} checked={part === at} disabled={!row || working} onChange={() => { setPart(at); if (row) look(row, at); }} />
                    <span className="min-w-0 truncate" title={p.mesh}>{p.mesh}{p.held ? "" : " (not in the client)"}{p.fits ? "" : " (another kind of file)"}</span>
                  </label>
                </li>
              ))}
            </ul>
          )}
          {l.files.length > 0 && (
            <ul aria-label="Files that change" className="mt-1">
              {l.files.map((f) => (
                <li key={f.path} data-link-file={f.what} className="break-all text-text-0">{linkFileWords(f)}</li>
              ))}
            </ul>
          )}
          {l.stops.map((stop) => (
            <p key={stop} role="alert" className="mt-1 text-err">{stop}</p>
          ))}
          {l.notes.map((note) => (
            <p key={note} className="mt-1 text-text-2">{note}</p>
          ))}
        </div>
      )}
      <div className="mt-2 flex justify-end gap-1.5">
        <Button type="button" disabled={busy || working || !row} onClick={() => row && look(row, part)} title={row ? undefined : "Select one row in an open table of a client first"}>{looked ? "Look again" : "Look at the link"}</Button>
        <Button type="button" tone="primary" disabled={busy || working || held !== null} onClick={() => void make()} title={held ?? undefined}>Link</Button>
      </div>
    </Section>
  );
}
