import { lazy, Suspense, useEffect, useState } from "react";
import { AppWindow, CircleAlert, CircleCheck, Copy, FileSearch, FolderOpen, HardDrive, Keyboard, ListFilter, PanelRightClose, PanelRightOpen, RefreshCw, X } from "lucide-react";
import { ASSET_LABEL, assetTypeOf } from "./assets";
import { api, errorMessage, type ArchiveView } from "../lib/api";
import { CATEGORY_LABEL, baseName, formatBytes, formatCount } from "../lib/format";
import { useApp } from "../stores/app";
import { Badge, Button, IconButton, KeyValue, SectionLabel, SupportBadge } from "../components/ui/primitives";
import { LegacyFormat } from "./legacy/route";
import { ClientEvidence } from "./legacy/ClientEvidence";
import { ClientEpisodeProfile } from "./legacy/EpisodeProfiles";
import { fileAskOf } from "./uses/ask";
import { TexturePeek } from "./texture/Peek";

// The lists of what names a file read the client's tables: loaded when Links is first shown.
const FileUses = lazy(() => import("./uses/FileUses").then((m) => ({ default: m.FileUses })));

/** What a file's Properties show (Direction D v31's quick look: its facts, its links, its bytes). */
type View = "details" | "links" | "bytes";
const VIEW_LABEL: Record<View, string> = { details: "Details", links: "Links", bytes: "Bytes" };

const PREVIEW_BYTES = 4096;

function HexView({ bytes }: { bytes: Uint8Array }) {
  const lines: string[] = [];
  // Eight bytes a line: offset, bytes and text all fit the inspector's width.
  for (let off = 0; off < bytes.length; off += 8) {
    const slice = bytes.subarray(off, off + 8);
    const hex = Array.from(slice, (b) => b.toString(16).padStart(2, "0")).join(" ").padEnd(23, " ");
    const ascii = Array.from(slice, (b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : "·")).join("");
    lines.push(`${off.toString(16).padStart(4, "0")} ${hex} ${ascii}`);
  }
  return (
    <pre className="overflow-x-auto rounded-sm border border-line bg-bg-0 px-1.5 py-2 font-mono text-2xs leading-[1.55] text-text-1" data-selectable>
      {lines.join("\n")}
    </pre>
  );
}

const INSPECTOR = "flex h-full w-[clamp(316px,24vw,370px)] shrink-0 flex-col border-l border-line bg-bg-1";

function InspectorHeader({ onClear, onHide, embedded }: { onClear?: () => void; onHide?: () => void; embedded: boolean }) {
  // In the drawer its tabs are the heading; only a file's own Close is left to show.
  if (embedded) return onClear ? <div className="flex h-9 shrink-0 items-center justify-end border-b border-line pr-2"><IconButton icon={X} label="Close file details" onClick={onClear} /></div> : null;
  return (
    <header className="flex h-[49px] shrink-0 items-center gap-2 border-b border-line pr-2 pl-4">
      <FileSearch size={16} className="text-text-2" />
      <h2 className="mr-auto text-sm font-semibold">Inspector</h2>
      {onHide && <IconButton icon={PanelRightClose} label="Collapse inspector" onClick={onHide} />}
      {onClear && <IconButton icon={X} label="Close file details" onClick={onClear} />}
    </header>
  );
}

function CopyValue({ label, text }: { label: string; text: string }) {
  const toast = useApp((s) => s.toast);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      toast("ok", "Copied " + label);
    } catch {
      toast("error", "Clipboard unavailable. Select the text and copy it manually.");
    }
  };
  return <IconButton className="shrink-0" icon={Copy} label={"Copy " + label} onClick={copy} />;
}

/** The client itself stays in view until a file is inspected. No scan or read of the files is needed. */
function ArchiveOverview({ archive }: { archive: ArchiveView }) {
  const [expanded, setExpanded] = useState(false);
  const client = archive.client;
  const entries = archive.extensions.filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
  const total = client?.files ?? archive.entryCount;
  const name = client?.name ?? baseName(archive.path);
  const Icon = client?.folder ? FolderOpen : HardDrive;
  const label = (ext: string) => !ext ? "No extension" : ext.startsWith("(") ? ext : "." + ext;
  const most = entries.slice(0, 5);
  const other = Math.max(0, total - most.reduce((n, [, count]) => n + count, 0));
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="studio-heading border-b border-line p-4">
        <div className="flex items-center gap-2.5">
          <Icon size={19} strokeWidth={1.5} className="shrink-0 text-gold" />
          <h3 className="min-w-0 flex-1 truncate text-lg font-semibold tracking-tight" title={name}>{name}</h3>
          <CopyValue label="client path" text={archive.path} />
        </div>
        <div className="mt-1 font-mono text-2xs break-all text-text-2" data-selectable>{archive.path}</div>
        <dl className="mt-5 flex items-start gap-4">
          <div>
            <dt className="text-xs text-text-2">Files</dt>
            <dd className="text-lg font-semibold tracking-tight tabular">{formatCount(total)}</dd>
          </div>
          <div>
            <dt className="text-xs text-text-2">Folders</dt>
            <dd className="text-lg font-semibold tracking-tight tabular">{formatCount(archive.client?.folders ?? 0)}</dd>
          </div>
        </dl>
        <div className="mt-3 flex items-center justify-between border-t border-line pt-2 text-xs text-text-2">
          {client && !client.folder ? "data.saf" : "Size"}
          <span className="font-mono text-text-0">{formatBytes(client?.safBytes ?? archive.totalSize)}</span>
        </div>
        {client && (
          <details className="mt-2 border-t border-line pt-2 text-xs text-text-2">
            <summary className="flex cursor-pointer items-center justify-between" title="The rules this client's files are read and written by. Open it for what differs from the other profile.">
              Format profile
              <span className="text-text-0">{client.profile?.name ?? `Not known (index version ${client.version})`}</span>
            </summary>
            {client.profile ? (
              <dl className="mt-2 flex flex-col gap-1.5" data-selectable>
                {client.profile.differences.map((d) => (
                  <div key={d.format}>
                    <dt className="font-mono text-2xs text-text-0">{d.format}</dt>
                    <dd className="text-2xs leading-snug">{d.rule}</dd>
                  </div>
                ))}
                <div className="text-2xs leading-snug text-text-3">Every other map, model and effect format is read by one rule in both profiles. A table (.SData) has its own form in each of Episodes 4, 5, 6 and 8, chosen table by table.</div>
              </dl>
            ) : (
              <p className="mt-2 text-2xs leading-snug">The number after SAH in this client's index is one no known client has, so its maps and models are shown by the rule that reads them and are not written.</p>
            )}
          </details>
        )}
        {client && <ClientEvidence key={archive.id} archiveId={archive.id} />}
        {client && <ClientEpisodeProfile key={`profile-${archive.id}`} archiveId={archive.id} />}
      </div>
      <div className="p-4">
        {entries.length > 0 && (
          <section aria-label="Most common file types">
            <SectionLabel>File types</SectionLabel>
            <div className="mt-3 mb-2 flex h-2.5 overflow-hidden rounded-xs bg-bg-4" aria-hidden>
              {most.map(([ext, n], i) => <span key={ext} className={`file-swatch swatch-${i}`} style={{ flex: n }} />)}
              {other > 0 && <span style={{ flex: other }} />}
            </div>
            {(expanded ? entries : most).map(([ext, count], i) => (
              <div key={ext} className="grid h-7 grid-cols-[7px_1fr_4rem_auto] items-center gap-2 font-mono text-2xs">
                <span className={`file-swatch size-[7px] rounded-xs swatch-${Math.min(i, 5)}`} />
                <span className="truncate text-text-1" title={label(ext)}>{label(ext)}</span>
                <span className="text-right text-text-3 tabular">{(count * 100 / Math.max(1, total)).toFixed(1)}%</span>
                <span className="min-w-12 text-right tabular">{formatCount(count)}</span>
              </div>
            ))}
            {entries.length > 5 && (
              <button type="button" aria-expanded={expanded} className="mt-2 text-xs font-medium text-gold hover:underline" onClick={() => setExpanded(!expanded)}>
                {expanded ? "Show fewer" : `Show all ${formatCount(entries.length)} types`}
              </button>
            )}
          </section>
        )}
        {client && !client.folder && (
          <div className="mt-4 border-t border-line pt-3">
            <div className="flex items-center justify-between">
              <SectionLabel>Index SHA-256</SectionLabel>
              <CopyValue label="index SHA-256" text={client.indexSha256} />
            </div>
            <div className="font-mono text-2xs break-all text-text-2" data-selectable>{client.indexSha256}</div>
          </div>
        )}
        <div className="mt-5 flex gap-2 border-t border-line pt-4 text-xs leading-relaxed text-text-2">
          <Keyboard size={16} className="mt-px shrink-0" />
          <p>{client ? "Select a file, or point at a table, to see its format and bytes here." : "Select a file to inspect its format and bytes."}</p>
        </div>
      </div>
    </div>
  );
}

/** `embedded`: as the Properties of the right drawer (features/drawer), which has the frame, the heading and the way
 *  to hide it. */
export function Inspector({ embedded = false }: { embedded?: boolean } = {}) {
  const current = useApp((s) => {
    const tab = s.tabs.find((t) => t.key === s.activeTab);
    return tab?.kind === "archive" && tab.archiveId !== undefined ? s.archives[tab.archiveId] : undefined;
  });
  const inspector = useApp((s) => s.inspector);
  const setInspector = useApp((s) => s.setInspector);
  const [collapsed, setCollapsed] = useState(false);
  const [view, setView] = useState<View>("details");
  const showBytes = view === "bytes";
  // Links: how many rows name the file, once read, and a number that moves to read them anew.
  const [found, setFound] = useState<{ of: string; rows: number } | null>(null);
  const [again, setAgain] = useState(0);
  // The bytes read, or why not, of the file they were read for: another file's are never drawn as this one's.
  const [bytesRead, setBytesRead] = useState<{ of: string; bytes?: Uint8Array; error?: string } | null>(null);

  useEffect(() => {
    setBytesRead(null);
    if (collapsed || !showBytes || !inspector?.detail.verified || (current && current.id !== inspector.archiveId)) return;
    let live = true;
    const of = `${inspector.archiveId}:${inspector.detail.index}`;
    api
      .archiveEntryBytes(inspector.archiveId, inspector.detail.index, PREVIEW_BYTES)
      .then((bytes) => live && setBytesRead({ of, bytes }))
      .catch((e) => live && setBytesRead({ of, error: errorMessage(e) }));
    return () => {
      live = false;
    };
  }, [inspector, showBytes, collapsed, current]);

  const client = useApp((s) => (s.inspector ? s.archives[s.inspector.archiveId]?.client : undefined));
  // An archive tab shows only its own entry; another archive's (the last tab's) is not shown here.
  const elsewhere = current && inspector && current.id !== inspector.archiveId;
  const clear = () => {
    setInspector(null);
    setView("details");
  };

  const Frame = embedded ? "div" : "aside";
  const frame = embedded ? "flex min-h-0 flex-1 flex-col" : INSPECTOR;
  if (collapsed && !embedded) {
    return (
      <aside className="flex w-11 shrink-0 justify-center border-l border-line bg-bg-1 pt-2.5">
        <IconButton icon={PanelRightOpen} label="Show inspector" onClick={() => setCollapsed(false)} />
      </aside>
    );
  }
  const hide = embedded ? undefined : () => setCollapsed(true);

  if (!inspector || elsewhere) {
    return (
      <Frame className={frame}>
        <InspectorHeader onHide={hide} embedded={embedded} />
        {current ? <ArchiveOverview key={current.id} archive={current} /> : (
          <div className="flex flex-1 flex-col items-center justify-center gap-2 px-8 text-center">
            <ListFilter size={26} strokeWidth={1.35} className="mb-2 text-text-3" />
            <h3 className="text-sm font-medium">No file selected</h3>
            <span className="text-xs text-text-2">Select a file to check its format, storage and integrity or preview its bytes.</span>
          </div>
        )}
      </Frame>
    );
  }

  const d = inspector.detail;
  const openAsset = useApp.getState().openAsset;
  // Links are of an open client's file: an archive that is no client has no tables to name its files.
  const views: View[] = client ? ["details", "links", "bytes"] : ["details", "bytes"];
  const shown: View = views.includes(view) ? view : "details";
  const of = `${inspector.archiveId}:${d.index}`;
  const preview = bytesRead?.of === of ? (bytesRead.bytes ?? null) : null;
  const previewError = bytesRead?.of === of ? (bytesRead.error ?? null) : null;
  const rows = found && found.of === of ? found.rows : null;
  const asked = client ? fileAskOf(inspector.archiveId, d.index, d.name) : null;
  const assetType = assetTypeOf(d.format.id, d.name);
  const general = (
    <div className="mb-1 flex flex-wrap items-center gap-1.5">
      <span className="text-sm text-text-0">{d.format.label}</span>
      <SupportBadge level={d.format.support} />
      {d.format.magic_ok === true && <Badge tone="ok">Magic OK</Badge>}
      {d.format.magic_ok === false && <Badge tone="err">Magic mismatch</Badge>}
    </div>
  );
  return (
    <Frame className={frame}>
      <InspectorHeader onClear={clear} onHide={hide} embedded={embedded} />
      <div key={inspector.archiveId + ":" + d.index} className="min-h-0 flex-1 overflow-y-auto p-4">
        <div className="mb-3">
          <div className="flex items-start gap-2">
            <h3 className="min-w-0 flex-1 text-lg leading-snug font-semibold break-all text-text-0" data-selectable>
              {baseName(d.name)}
            </h3>
            <CopyValue label="file path" text={d.name} />
          </div>
          <div className="mt-1 font-mono text-2xs break-all text-text-2" data-selectable>
            {d.name}
          </div>
        </div>

        <div className={`mb-3 flex items-start gap-2 rounded-sm border px-2.5 py-2 text-xs ${d.verified ? "border-ok/30 bg-ok/5" : "border-err/30 bg-err/5"}`}>
          {d.verified ? <CircleCheck size={14} className="mt-px shrink-0 text-ok" /> : <CircleAlert size={14} className="mt-px shrink-0 text-err" />}
          <span className="text-text-1">
            {!d.verified ? d.verifyError : client?.folder ? "Read from the extracted folder." : "Read from data.saf."}
          </span>
        </div>

        <div className="my-4 flex gap-4 border-b border-line" role="group" aria-label="Inspector view">
          {views.map((v) => {
            const active = shown === v;
            return (
              <button key={v} type="button" data-inspector-view={v} aria-pressed={active} title={v === "links" ? "Links: the rows of this client's tables that name this file, and for a map what the map names" : undefined} onClick={() => setView(v)}
                className={"-mb-px border-b-2 px-1 pb-2 text-xs font-semibold " + (active ? "border-gold text-text-0" : "border-transparent text-text-2 hover:text-text-0")}>
                {VIEW_LABEL[v]}
                {v === "links" && rows !== null && <span className="ml-1.5 font-mono font-normal text-text-2 tabular">{rows.toLocaleString("en-US")}</span>}
              </button>
            );
          })}
        </div>
        {shown === "links" && asked && (
          <div data-inspector-links>
            <Suspense fallback={<p role="status" aria-busy="true" className="text-xs text-text-2">Reading…</p>}>
              <FileUses asked={asked} again={again} close={() => undefined} onFound={(n) => setFound(n === null ? null : { of, rows: n })} />
            </Suspense>
            <Button tone="ghost" icon={RefreshCw} className="mt-3" onClick={() => setAgain((x) => x + 1)} title="Reads the client's tables again if one changed, and asks again">Read again</Button>
          </div>
        )}
        <div hidden={shown !== "details"}>
          {assetType === "texture" && <TexturePeek archiveId={inspector.archiveId} entry={d.index} name={d.name} />}
          <SectionLabel className="mb-2">Format</SectionLabel>
          {/* A file is named exactly by its reader first (loaded on first use). */}
          <Suspense fallback={general}>
            <LegacyFormat archiveId={inspector.archiveId} detail={d} general={general} />
          </Suspense>
          <div className="mb-1 text-2xs text-text-3">{CATEGORY_LABEL[d.format.category]}</div>
          {d.format.detail && <div className="mb-3 font-mono text-2xs text-text-2" data-selectable>{d.format.detail}</div>}

          <SectionLabel className="mt-4 mb-2">Entry</SectionLabel>
          <KeyValue
            rows={[
              ["Size", formatBytes(d.size)],
              ["Stored", formatBytes(d.size)], // a client's files are kept as they are, never compressed
              ["Folder", d.folder || "—"],
            ]}
          />
          <div className="mt-2 text-2xs text-text-2">{d.storage}</div>
          {d.sha256 && (
            <div className="mt-3">
              <div className="flex items-center justify-between">
                <SectionLabel>SHA-256</SectionLabel>
                <CopyValue label="SHA-256" text={d.sha256} />
              </div>
              <div className="font-mono text-2xs break-all text-text-2" data-selectable>{d.sha256}</div>
            </div>
          )}
        </div>
        {shown === "bytes" && <div>
          <div className="mt-4 mb-2 flex items-center justify-between">
            <SectionLabel>Bytes</SectionLabel>
            <span className="text-2xs text-text-3">first {formatBytes(Math.min(PREVIEW_BYTES, d.size))}</span>
          </div>
          {previewError && <div className="text-xs text-err">{previewError}</div>}
          {!d.verified && <div className="text-xs text-text-3">No preview: the entry did not verify.</div>}
          {!preview && !previewError && d.verified && <div className="text-xs text-text-2">Reading bytes…</div>}
          {preview && (preview.length ? <HexView bytes={preview} /> : <div className="text-xs text-text-3">Empty entry.</div>)}
        </div>}
      </div>
      <div className="grid grid-cols-2 gap-2 border-t border-line p-3 empty:hidden">
        {assetType && (
          <Button
            className="col-span-2 justify-center"
            tone="tinted"
            icon={AppWindow}
            disabled={!d.verified}
            onClick={() => openAsset(assetType, inspector.archiveId, d.index, d.name)}
          >
            Open in {ASSET_LABEL[assetType]}
          </Button>
        )}
      </div>
    </Frame>
  );
}
