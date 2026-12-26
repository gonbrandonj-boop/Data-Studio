// What a record leads to that is no row of a table: the Files, Texts and Maps tabs of the window on one record
// (UsesLayer). Each reads only, says how every line stands (besideRules.ts), and opens the row, the file or the map a line
// is about; a map opens in the studio's own viewer and nothing is changed from here.
import type { ReactNode } from "react";
import type { LabelTarget } from "../../lib/api";
import type { BrokenLink, LinkTable } from "../../lib/links";
import { linkPlace } from "../../lib/links";
import { graphApi, type FileLine, type MapFile, type RecordFiles, type RecordMaps, type RecordTexts, type Unread } from "../../lib/legacy/graph";
import { Badge, Button } from "../../components/ui/primitives";
import { FOLD } from "../legacy/OperationUI";
import { openClientFile, openLegacyFile } from "../legacy/openFile";
import type { UsesAsk } from "./ask";
import { leaveForms } from "../record/leaveForms";
import { FILE_STATE, MODEL_STATE, filesSaid, languageName, mapKind, mapsSaid, modelSaid, pickedRow, rowLine, textsSaid, throughSaid } from "./besideRules";
import { current, useRead } from "./read";

export type OpenRow = (table: LinkTable, line: BrokenLink) => void;

/** The tables and files that could not be read: what stands between a list and the whole answer. */
export function NotRead({ unread }: { unread: readonly Unread[] }) {
  if (!unread.length) return null;
  return (
    <details open className={FOLD}>
      <summary className="cursor-pointer text-sm font-medium text-warn">Not read: {unread.length.toLocaleString("en-US")}</summary>
      <ul className="mt-2 flex flex-col gap-1 text-xs text-text-1" data-selectable>
        {unread.map((u) => <li key={u.title}><span className="font-medium text-text-0">{u.title}</span> <span className="text-text-2">was not read: {u.why}</span></li>)}
      </ul>
    </details>
  );
}

function Reading({ reading, problem }: { reading: boolean; problem: string | null }) {
  return (
    <>
      {reading && <p className="text-sm text-text-2" role="status">Reading the client…</p>}
      {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
    </>
  );
}

const rowButton = "min-w-0 flex-1 rounded-xs px-1.5 py-1 text-left text-xs hover:bg-bg-3";

/** Opens the bytes of a file of the client that a line found, in hex. */
function openBytesOf(close: () => void, archiveId: number, f: { entry: number | null; name: string | null }): void {
  if (f.entry === null || f.name === null) return;
  const at = { entry: f.entry };
  const name = f.name;
  if (!leaveForms()) return;
  close();
  window.setTimeout(() => openLegacyFile(archiveId, at, name, true), 0);
}

/** Opens a file of the client that a line found. */
export function openFound(close: () => void, archiveId: number, f: { entry: number | null; name: string | null; formatId: string | null }): void {
  if (f.entry === null || f.name === null || f.formatId === null) return;
  const row = { index: f.entry, name: f.name, formatId: f.formatId };
  if (!leaveForms()) return;
  close();
  window.setTimeout(() => openClientFile(archiveId, row), 0);
}

function FileRow({ file, table, openRow, openFile, openBytes }: { file: FileLine; table: LinkTable | undefined; openRow: OpenRow; openFile: () => void; openBytes: () => void }) {
  const s = FILE_STATE[file.state];
  return (
    <li className="flex items-start gap-2 py-1">
      <button type="button" title="Open the row that names this file" disabled={!table} onClick={() => table && openRow(table, rowLine(file))} className={rowButton}>
        <Badge tone={s.tone} title={s.says}>{s.word}</Badge>{" "}
        <span className="font-medium break-all text-text-0" data-selectable>{file.file}</span>{" "}
        <span className="text-text-2">{file.what}, named in {table?.title ?? "a table"}, {linkPlace(file.path)} ({throughSaid(file.through)})</span>
        {file.fallback && <span className="block text-warn">The game takes {file.fallback} in its place.</span>}
      </button>
      {file.entry !== null && <Button tone="ghost" className="shrink-0" title="Open the file" onClick={openFile}>Open file</Button>}
      {file.entry !== null && <Button tone="ghost" className="shrink-0" title="The file's bytes as they are in the client, in hex. Reads only" onClick={openBytes}>Bytes</Button>}
    </li>
  );
}

/** The files and models the record names. */
export function FilesOf({ asked, again, openRow, close }: { asked: UsesAsk; again: number; openRow: OpenRow; close: () => void }) {
  const read = useRead<RecordFiles>(`files ${asked.archiveId} ${asked.target} ${asked.key}`, () => current(asked.archiveId, () => graphApi.recordFiles(asked.archiveId, asked.target, asked.key)), again);
  const f = read.found;
  return (
    <>
      <Reading reading={read.reading} problem={read.problem} />
      {f && (
        <>
          <p className="text-sm font-medium text-text-0" aria-live="polite">{filesSaid(f, f.files.length)}</p>
          {f.models.length > 0 && (
            <details open className={FOLD}>
              <summary className="cursor-pointer text-sm font-medium text-text-0">Models it picks <span className="font-normal text-text-2 tabular">({f.models.length.toLocaleString("en-US")})</span></summary>
              <ul className="mt-2 flex flex-col divide-y divide-line">
                {f.models.map((m, n) => {
                  const s = MODEL_STATE[m.state];
                  const picked = pickedRow(m);
                  const list = m.catalog === null ? undefined : f.tables[m.catalog];
                  return (
                    <li key={n} className="flex items-start gap-2 py-1">
                      <button type="button" title="Open the row that picks it" onClick={() => f.tables[m.table] && openRow(f.tables[m.table]!, rowLine(m))} className={rowButton}>
                        <Badge tone={s.tone} title={s.says}>{s.word}</Badge>{" "}
                        <span className="font-medium text-text-0">{modelSaid(m)}</span>{" "}
                        <span className="text-text-2">picked in {f.tables[m.table]?.title ?? "a table"}, {linkPlace(m.path)}</span>
                      </button>
                      {picked && list && <Button tone="ghost" className="shrink-0" title={`Open that record in ${list.title}`} onClick={() => openRow(list, picked)}>Open model</Button>}
                    </li>
                  );
                })}
              </ul>
            </details>
          )}
          {f.files.length > 0 && (
            <details open className={FOLD}>
              <summary className="cursor-pointer text-sm font-medium text-text-0">Files <span className="font-normal text-text-2 tabular">({f.filesFound.toLocaleString("en-US")})</span></summary>
              <ul className="mt-2 flex flex-col divide-y divide-line">
                {f.files.map((file, n) => (
                  <FileRow key={n} file={file} table={f.tables[file.table]} openRow={openRow} openFile={() => openFound(close, file.archiveId ?? asked.archiveId, { entry: file.entry, name: file.entryName, formatId: file.formatId })} openBytes={() => openBytesOf(close, file.archiveId ?? asked.archiveId, { entry: file.entry, name: file.entryName })} />
                ))}
              </ul>
            </details>
          )}
          <NotRead unread={f.unread} />
        </>
      )}
    </>
  );
}

/** The record's texts, in every language read for its table. */
export function TextsOf({ asked, again, openRow }: { asked: UsesAsk; again: number; openRow: OpenRow }) {
  const read = useRead<RecordTexts>(`texts ${asked.archiveId} ${asked.target} ${asked.key}`, () => current(asked.archiveId, () => graphApi.recordTexts(asked.archiveId, asked.target, asked.key)), again);
  const t = read.found;
  return (
    <>
      <Reading reading={read.reading} problem={read.problem} />
      {t && (
        <>
          <p className="text-sm font-medium text-text-0" aria-live="polite">{textsSaid(t, t.lines.length)}</p>
          <p className="text-xs text-text-2">These are the record's own texts. Texts of other records that mention it in words are no references: Find searches them.</p>
          {t.lines.length > 0 && (
            <ul className="flex flex-col divide-y divide-line">
              {t.lines.map((line, n) => {
                const table = t.tables[line.table];
                return (
                  <li key={n} className="py-1">
                    <button type="button" title="Open the row at this field" disabled={!table} onClick={() => table && openRow(table, line)} className={`${rowButton} w-full`}>
                      <span className="font-medium text-text-0">{line.field || "text"}</span>{" "}
                      <span className="text-text-2">in {table?.title ?? "a table"}, {linkPlace(line.path)}</span>
                      <span className="mt-1 flex flex-col gap-0.5">
                        {line.texts.map((text) => (
                          <span key={text.language} className="flex gap-2">
                            <span className="w-28 shrink-0 text-text-2">{languageName(text.language)}</span>
                            {text.text === null ? <Badge tone="err" title="This language's file was read and has no text for this field of this record.">missing</Badge> : <span className="min-w-0 break-words text-text-1" data-selectable>{text.text}</span>}
                          </span>
                        ))}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
          <NotRead unread={t.unread} />
        </>
      )}
    </>
  );
}

/** A map file as a line names it, with what opens it. */
export function MapTitle({ map, extra }: { map: MapFile; extra?: ReactNode }) {
  return (
    <>
      <Badge tone="neutral">{mapKind(map)}</Badge>{" "}
      <span className="font-medium break-all text-text-0" data-selectable>{map.title}</span>
      {extra}
    </>
  );
}

/** The maps that name the record. Maps open in the studio's own viewers; nothing is changed from here. */
export function MapsOf({ asked, again, close }: { asked: UsesAsk; again: number; close: () => void }) {
  const read = useRead<RecordMaps>(`maps ${asked.archiveId} ${asked.target} ${asked.key}`, () => current(asked.archiveId, () => graphApi.recordMaps(asked.archiveId, asked.target, asked.key)), again);
  const m = read.found;
  return (
    <>
      <Reading reading={read.reading} problem={read.problem} />
      {m && (
        <>
          <p className="text-sm font-medium text-text-0" aria-live="polite">{mapsSaid(m, asked.target as LabelTarget)}</p>
          {m.lines.length > 0 && (
            <ul className="flex flex-col divide-y divide-line">
              {m.lines.map((line, n) => {
                const map = m.maps[line.map];
                if (!map) return null;
                return (
                  <li key={n} className="flex items-start gap-2 py-1">
                    <div className="min-w-0 flex-1 px-1.5 py-1 text-xs">
                      <MapTitle map={map} extra={<span className="text-text-2"> names it {line.times === 1 ? "once" : `${line.times.toLocaleString("en-US")} times`}: {line.places.join(", ")}{line.times > line.places.length ? ", …" : ""}</span>} />
                    </div>
                    {map.entry !== null && <Button tone="ghost" className="shrink-0" title="Open the map. It is shown, not changed." onClick={() => openFound(close, map.archiveId ?? asked.archiveId, { entry: map.entry, name: map.title, formatId: map.formatId })}>Open map</Button>}
                  </li>
                );
              })}
            </ul>
          )}
          <NotRead unread={m.unread} />
        </>
      )}
    </>
  );
}
