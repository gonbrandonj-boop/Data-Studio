// The header of an old client's extracted folder in the client view: the same view as a
// data.sah's, its source the folder. It has no data.sah, data.saf or offsets; its saves keep what they replace or remove
// in its place's work folder ("Kept files…"); Refresh lists it again after other programs changed it.
import { lazy, Suspense, useState } from "react";
import { FolderOpen, History, RefreshCw } from "lucide-react";
import { errorMessage, type ArchiveView } from "../../lib/api";
import { cutOffText, leftOutText } from "../../lib/folderText";
import { legacyApi } from "../../lib/legacy/openApi";
import { formatBytes, formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { followTabs, shownPlaces } from "./follow";
import { Banner } from "../../components/ui/Banner";
import { Badge, Button } from "../../components/ui/primitives";

const KeptFiles = lazy(() => import("../KeptFiles"));

/** What the studio's view of the folder means for other programs. */
const OUTSIDE =
  "The studio holds no file of this folder: other programs can change it while it is open here. Refresh lists the folder again. A file changed outside the studio since it was listed is never saved over.";

/** The open extracted folder's tab shows it as listed now, under the same id; its change list is found again there.
 *  With `episode8`, the folder is read as that episode's from now on. Each tab on one of its files
 *  follows the file to its place now, or says it is gone; the inspector, which names a file by its place, closes. */
async function refresh(id: number, episode8?: boolean): Promise<void> {
  const { toast } = useApp.getState();
  try {
    const asked = shownPlaces(useApp.getState().tabs, id);
    const { archive: view, follow, notKept } = await legacyApi.refresh(id, episode8, asked);
    useApp.setState((s) => ({
      archives: { ...s.archives, [id]: view },
      tabs: followTabs(s.tabs, id, asked, follow),
      inspector: s.inspector?.archiveId === id ? null : s.inspector,
    }));
    // The folder was listed again all the same, so the tabs followed their files first.
    if (notKept) toast("error", notKept, "message");
  } catch (e) {
    toast("error", `${episode8 === undefined ? "The folder was not read again" : "The episode was not changed"}: ${errorMessage(e)}`, "message");
  }
}

/** The episode the folder keeps, asked again. No file of the folder is written; refused while changes wait. */
function askEpisode(episode8: boolean, run: (episode8: boolean) => void): void {
  useApp.getState().askConfirm({
    title: "Which episode are these files from?",
    text: `The folder is read as ${episode8 ? "Episode 8" : "Episode 4, 5 or 6"}'s files now. Episode 8 keeps its files in another form than Episodes 4, 5 and 6: choose the episode its client is. No file of the folder is written, and the folder is read again. While changes wait to be saved, it is not changed.`,
    yes: "Episode 8",
    onYes: () => run(true),
    also: { label: "Episode 4, 5 or 6", onClick: () => run(false) },
  });
}

export function FolderHeader({ archive }: { archive: ArchiveView }) {
  const c = archive.client!;
  const [kept, setKept] = useState(false);
  const [busy, setBusy] = useState(false);
  const [read, setRead] = useState<string[]>([]); // the cut-off saves the user closed
  const leftOut = leftOutText(c);
  const item = (label: string, value: string, title?: string) => (
    <span className="min-w-0 truncate text-xs text-text-1 tabular first:flex-1 first:font-mono first:text-text-0" title={title}>
      {label === "Folder" && <FolderOpen size={15} aria-hidden className="mr-2 inline text-gold" />}<span className="sr-only">{label} </span>{value}
    </span>
  );
  return (
    <>
      {c.cutOff
        .filter((x) => !read.includes(`${x.name} ${x.atMs}`))
        .map((x) => (
          <Banner key={`${x.name} ${x.atMs}`} tone={x.back ? "warn" : "err"} title={x.back ? "A save was cut off" : "A file is missing"} onDismiss={() => setRead((r) => [...r, `${x.name} ${x.atMs}`])}>
            {cutOffText(x, new Date(x.atMs).toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "medium" }))}
          </Banner>
        ))}
      <div className="studio-toolstrip flex flex-col gap-2 border-b border-line px-3 py-2.5">
        <div className="flex items-center gap-3">
          {item("Folder", archive.path, `${archive.path}\n${formatCount(c.files)} files, ${formatCount(c.folders)} folders, ${formatBytes(c.safBytes)}`)}
          {item("Format", `Extracted folder, ${c.version === 1 ? "Episode 8" : "Episode 4 to 6"}`, "An old client's files, extracted: no data.sah or data.saf, so no offsets and no index hash. Its episode is kept with the folder: the client it was extracted from, its files, or your answer when it first opened.")}
          <span className="hidden shrink-0 gap-3 font-mono text-2xs text-text-2 @min-[820px]:flex">
            <span>{formatCount(c.files)} files</span>
            <span>{formatCount(c.folders)} folders</span>
            <span title={formatCount(c.safBytes) + " bytes in its files"}>{formatBytes(c.safBytes)}</span>
          </span>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          <Button
            tone="ghost"
            aria-haspopup="dialog"
            disabled={busy}
            title="Choose the episode these files are from again"
            onClick={() =>
              askEpisode(c.version === 1, (episode8) => {
                setBusy(true);
                void refresh(archive.id, episode8).finally(() => setBusy(false));
              })
            }
          >
            Change episode…
          </Button>
          <Button tone="ghost" icon={History} aria-haspopup="dialog" onClick={() => setKept(true)} title="The files this folder's saves replaced or removed, to put back">
            Kept files…
          </Button>
          <Button
            tone="ghost"
            icon={RefreshCw}
            disabled={busy}
            title="Read the folder again: files that were added, changed or removed in Windows"
            onClick={() => {
              setBusy(true);
              void refresh(archive.id).finally(() => setBusy(false));
            }}
          >
            Refresh
          </Button>
          <Badge title="Imports, replacements, renames, deletes and new folders wait in the change list under the tree. Only Save writes into the folder, and each file it replaces or removes is kept first in the studio's own folder for this folder.">
            Edits wait for Save
          </Badge>
        </div>
        {c.note && <p className="w-full text-xs text-warn">{c.note}</p>}
        {c.baseTaken && <p className="w-full text-2xs text-text-2">{c.baseTaken}</p>}
        {leftOut && <p className="w-full text-2xs text-text-2">{leftOut}</p>}
        <p className="w-full text-2xs text-text-2">{OUTSIDE}</p>
      </div>
      {kept && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Kept files" />}>
          <KeptFiles archiveId={archive.id} onClose={() => setKept(false)} />
        </Suspense>
      )}
    </>
  );
}
