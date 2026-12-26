// The "Client folder": the files beside data.sah and game.exe, each opened in the text
// editor (the text kinds) or in hex. Key material is never listed. Each file's exact format is named
// beside it once the list shows.

import { useEffect, useState } from "react";
import { Binary, FileText, FolderOpen } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { formatBytes } from "../../lib/format";
import { textApi, type RootFile } from "../../lib/legacy/textApi";
import { exactFormat, type Exact } from "../../lib/legacy/exactApi";
import { EmptyState, IconButton } from "../../components/ui/primitives";

export default function ClientFolder({ archiveId, onOpen }: { archiveId: number; onOpen: (name: string, hex: boolean) => void }) {
  const [files, setFiles] = useState<RootFile[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [exact, setExact] = useState<Record<string, Exact | null>>({});

  useEffect(() => {
    let live = true;
    textApi
      .rootFiles(archiveId)
      .then((f) => live && setFiles(f))
      .catch((e) => live && setError(errorMessage(e)));
    return () => void (live = false);
  }, [archiveId]);

  useEffect(() => {
    let live = true;
    setExact({});
    for (const f of files ?? []) {
      exactFormat(archiveId, { root: f.name })
        .then((e) => live && setExact((was) => ({ ...was, [f.name]: e })))
        .catch((e) => live && setExact((was) => ({ ...was, [f.name]: { name: "Its exact format could not be read", support: null, why: errorMessage(e), saf: null } })));
    }
    return () => void (live = false);
  }, [archiveId, files]);

  if (error) return <EmptyState icon={FolderOpen} title="The client's folder could not be read">{error}</EmptyState>;
  if (!files) return <EmptyState icon={FolderOpen} title="Reading the client's folder…" />;
  if (!files.length) return <EmptyState icon={FolderOpen} title="No files beside data.sah" />;

  return (
    // One list, edge to edge: a head line as a table's, then a line to each file.
    <div className="flex min-h-full flex-col">
      <div className="sticky top-0 z-10 flex h-[31px] items-center gap-2 border-b border-line bg-[var(--grid-head)] px-4 text-2xs font-semibold text-text-1" aria-hidden>
        <span className="flex-1">File name · {files.length}</span>
        <span>Size</span>
        <span className="w-16 text-right">Open as</span>
      </div>
      <ul className="divide-y divide-line border-b border-line" aria-label="Files beside data.sah">
        {files.map((f) => (
          <li key={f.name} className="group flex min-h-8 items-center gap-2 px-4 text-xs hover:bg-bg-3 focus-within:bg-bg-3">
            <button
              type="button"
              className="flex min-w-0 flex-1 items-center gap-2 py-2 text-left focus-visible:outline-offset-[-2px]"
              onDoubleClick={() => onOpen(f.name, !f.text)}
              onKeyDown={(event) => {
                if (event.key === "Enter") onOpen(f.name, !f.text);
              }}
              title={f.text ? "Double-click to open it as text" : "Double-click to show its bytes in hex"}
            >
              {f.text ? <FileText size={14} className="shrink-0 text-text-2" /> : <Binary size={14} className="shrink-0 text-text-3" />}
              <span className={`truncate font-medium text-text-0 ${exact[f.name] ? "max-w-[60%] shrink-0" : ""}`}>{f.name}</span>
              {exact[f.name] && (
                <span className="min-w-0 truncate text-2xs text-text-3" title={[exact[f.name]?.name, exact[f.name]?.why].filter(Boolean).join("\n")}>
                  {exact[f.name]?.name}
                </span>
              )}
            </button>
            <span className="shrink-0 font-mono text-2xs text-text-2 tabular">{formatBytes(f.size)}</span>
            <div className="flex w-16 shrink-0 justify-end gap-1">
              {f.text && <IconButton icon={FileText} label={`Open ${f.name} as text`} onClick={() => onOpen(f.name, false)} />}
              <IconButton icon={Binary} label={`Show ${f.name} in hex`} onClick={() => onOpen(f.name, true)} />
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
