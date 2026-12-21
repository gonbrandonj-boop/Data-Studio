// The effect workspace of an old client: every effect file of the client in a list that is searched and filtered by
// kind (effects, their meshes, enchant sets), and the one chosen in the effect inspector beside it: its preview with
// the playback bar, each emitter and its values, its textures. It reads only; "Edit in its own tab" opens the file's
// tab, which keeps its edits. Loaded on first use (route.ts).

import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { CircleAlert, Pencil, Search, Sparkles } from "lucide-react";
import { api, errorMessage, type ModelInfo } from "../../../lib/api";
import { formatBytes, formatCount } from "../../../lib/format";
import { foldersUnder } from "../../../lib/legacy/mapEditApi";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import { legacyApi } from "../../../lib/legacy/openApi";
import { Button, cx, EmptyState, TextInput } from "../../../components/ui/primitives";
import { openEntryEditor } from "../../assets";
import { Viewer } from "../../ModelViewer";
import { EFFECT_KINDS, countsOf, found, kindOf, sorted, windowOf, type EffectFile, type EffectKind } from "./browse";

/** A row of the list, in pixels. */
const ROW = 26;

/** Every effect file of the client, read once while the studio runs. shortcut: a file imported later is listed after
 *  the studio starts again; read again on the client's change list if that bites. */
const listed = new Map<number, Promise<EffectFile[]>>();
function effectFiles(archiveId: number): Promise<EffectFile[]> {
  let files = listed.get(archiveId);
  if (!files) {
    files = (async () => {
      const nodes = await legacyApi.tree(archiveId), root = nodes.findIndex((n) => n.parent === null);
      if (root < 0) return [];
      const folders = foldersUnder(nodes, root).filter((f) => nodes[f.index]!.files > 0);
      const rows = await Promise.all(folders.map(async (f) => (await legacyApi.folder(archiveId, f.index)).map((r) => ({ r, folder: f.path }))));
      return sorted(rows.flat().flatMap(({ r, folder }): EffectFile[] => {
        const kind = kindOf(r.formatId);
        return kind ? [{ entry: r.index, name: r.name, folder, kind, size: r.size, formatId: r.formatId, mark: r.mark }] : [];
      }));
    })();
    files.catch(() => listed.delete(archiveId));
    listed.set(archiveId, files);
  }
  return files;
}

/** What each client's workspace showed last: its search, its kind and its file. */
const kept = new Map<number, { query: string; kind: EffectKind | null; entry: number | null }>();

/** The document of entry `entry`, closed when another is chosen or the workspace goes. */
function useEffectDoc(archiveId: number, entry: number | null) {
  const [got, setGot] = useState<{ archiveId: number; entry: number; info?: ModelInfo; error?: string } | null>(null);
  useEffect(() => {
    // The document held is closed when another file is chosen: it is let go at once, so that choosing its file again
    // before the other has opened does not show the closed one.
    setGot(null);
    if (entry === null) return;
    let live = true, opened: number | null = null;
    modelsApi.effect(archiveId, entry).then(
      (info) => {
        if (!live) return void api.modelClose(info.modelId).catch(() => undefined);
        opened = info.modelId;
        setGot({ archiveId, entry, info });
      },
      (e: unknown) => live && setGot({ archiveId, entry, error: errorMessage(e) }),
    );
    return () => {
      live = false;
      if (opened !== null) void api.modelClose(opened).catch(() => undefined);
    };
  }, [archiveId, entry]);
  return got?.archiveId === archiveId && got.entry === entry ? got : null;
}

function Browser({ files, shown, chosen, onChoose }: { files: number; shown: EffectFile[]; chosen: number | null; onChoose: (f: EffectFile) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: 600 });
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => setView({ top: el.scrollTop, height: el.clientHeight });
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    measure();
    return () => watch.disconnect();
  }, []);
  // A new search starts at its first file.
  useEffect(() => void (box.current && (box.current.scrollTop = 0)), [shown]);
  const { first, end } = windowOf(view.top, view.height, ROW, shown.length);
  const at = shown.findIndex((f) => f.entry === chosen);
  const step = (e: KeyboardEvent) => {
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!by || shown.length === 0) return;
    e.preventDefault();
    const to = Math.max(0, Math.min(shown.length - 1, at < 0 ? 0 : at + by));
    onChoose(shown[to]!);
    const el = box.current;
    if (el) el.scrollTop = Math.max(Math.min(el.scrollTop, to * ROW), (to + 1) * ROW - el.clientHeight);
  };
  return (
    <div ref={box} role="listbox" tabIndex={0} aria-label="The client's effect files" aria-activedescendant={at < 0 ? undefined : `effect-file-${chosen}`} onKeyDown={step} onScroll={(e) => setView({ top: e.currentTarget.scrollTop, height: e.currentTarget.clientHeight })} className="min-h-0 flex-1 overflow-y-auto focus:outline-none focus-visible:ring-1 focus-visible:ring-gold/60">
      <div style={{ height: shown.length * ROW, position: "relative" }}>
        {shown.slice(first, end).map((f, i) => (
          <button
            key={f.entry} id={`effect-file-${f.entry}`} type="button" role="option" aria-selected={f.entry === chosen} data-effect-file={f.name} tabIndex={-1}
            onClick={() => onChoose(f)} title={`${f.folder}\\${f.name}${f.mark ? `: ${f.mark}` : ""}`}
            style={{ position: "absolute", top: (first + i) * ROW, height: ROW, left: 0, right: 0 }}
            className={cx("flex items-center gap-2 px-2 text-left text-xs", f.entry === chosen ? "bg-gold/15 text-text-0" : "text-text-1 hover:bg-bg-1")}
          >
            <span className={cx("min-w-0 flex-1 truncate font-mono", f.mark && "text-warn")}>{f.name}</span>
            <span className="shrink-0 truncate text-2xs text-text-3">{f.folder}</span>
            <span className="w-16 shrink-0 text-right font-mono text-2xs whitespace-nowrap text-text-3 tabular">{formatBytes(f.size)}</span>
          </button>
        ))}
      </div>
      {shown.length === 0 && <p className="p-3 text-xs text-text-2">{files === 0 ? "This client holds no effect file." : "No effect file has those words in its name."}</p>}
    </div>
  );
}

export default function EffectWorkspace({ archiveId }: { archiveId: number }) {
  const was = kept.get(archiveId);
  const [files, setFiles] = useState<EffectFile[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [query, setQuery] = useState(was?.query ?? "");
  const [kind, setKind] = useState<EffectKind | null>(was ? was.kind : "effect");
  const [entry, setEntry] = useState<number | null>(was?.entry ?? null);
  useEffect(() => {
    let live = true;
    effectFiles(archiveId).then((f) => live && setFiles(f), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [archiveId]);
  useEffect(() => void kept.set(archiveId, { query, kind, entry }), [archiveId, query, kind, entry]);
  const shown = useMemo(() => (files ? found(files, query, kind) : []), [files, query, kind]);
  const counts = useMemo(() => countsOf(files ?? []), [files]);
  const chosen = files?.find((f) => f.entry === entry) ?? null;
  const doc = useEffectDoc(archiveId, chosen ? chosen.entry : null);
  if (problem) return <EmptyState icon={CircleAlert} title="The client's files could not be listed">{problem}</EmptyState>;
  return (
    <div className="flex h-full min-h-0" role="group" aria-label="Effect workspace">
      <aside className="flex w-[26rem] max-w-[42%] shrink-0 flex-col border-r border-line" aria-label="Effect browser">
        <div className="flex flex-col gap-1.5 border-b border-line p-2">
          <label className="flex items-center gap-1.5 text-text-2">
            <Search size={13} aria-hidden />
            <TextInput aria-label="Search the effect files" placeholder="Search by name or folder" value={query} onChange={(e) => setQuery(e.target.value)} className="h-7! min-w-0 flex-1 text-xs!" />
          </label>
          <div className="flex flex-wrap gap-1" role="group" aria-label="The kind of effect file">
            {[{ id: null, label: "All", hint: "Every effect file of the client" }, ...EFFECT_KINDS].map((k) => (
              <button key={k.label} type="button" aria-pressed={kind === k.id} title={k.hint} onClick={() => setKind(k.id)} className={cx("min-h-6 rounded-sm border px-1.5 py-0.5 text-2xs", kind === k.id ? "border-gold/70 bg-gold/15 text-text-0" : "border-line text-text-2 hover:text-text-0")}>
                {k.label} {files ? formatCount(k.id === null ? files.length : counts[k.id]) : ""}
              </button>
            ))}
          </div>
          <p className="text-2xs text-text-2" role="status">{files === null ? "Reading the client's folders…" : `${formatCount(shown.length)} of ${formatCount(files.length)} effect files`}</p>
        </div>
        {files && <Browser files={files.length} shown={shown} chosen={entry} onChoose={(f) => setEntry(f.entry)} />}
      </aside>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {!chosen ? (
          <EmptyState icon={Sparkles} title="Choose an effect file">
            Its emitters play here with a timeline; each emitter's spawn, lifetime, size, colour and blend, its textures and its meshes are shown as the file holds them.
          </EmptyState>
        ) : (
          <>
            <div className="flex items-center gap-2 border-b border-line px-3 py-1.5 text-xs">
              <span className="min-w-0 flex-1 truncate font-mono text-text-0" title={`${chosen.folder}\\${chosen.name}`}>{chosen.folder}\{chosen.name}</span>
              {chosen.mark && <span className="truncate text-2xs text-warn" title={chosen.mark}>{chosen.mark}</span>}
              <Button icon={Pencil} onClick={() => openEntryEditor(archiveId, chosen.entry, chosen.formatId, chosen.name)} title="Opens the file in its own tab: an effect's values are changed and saved there, and its edits stay with that tab">
                {chosen.kind === "effect" ? "Edit in its own tab" : "Open in its own tab"}
              </Button>
            </div>
            <div className="min-h-0 flex-1">
              {doc?.error ? (
                <EmptyState icon={CircleAlert} title={/the studio /.test(doc.error) ? "The studio does not read this file" : "The client does not read this file"}>{doc.error}</EmptyState>
              ) : doc?.info ? (
                <Viewer key={doc.info.modelId} info={doc.info} />
              ) : (
                <p className="p-6 text-sm text-text-2">Reading…</p>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
