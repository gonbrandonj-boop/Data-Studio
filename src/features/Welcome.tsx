// Home before a project is open.
import { lazy, Suspense, useEffect, useState } from "react";
import {
  AppWindow, Archive, ArrowUpRight, FileArchive, FileLock2, FileSpreadsheet, Folder, 
  Image, Layers, MousePointer2, Search, type LucideIcon,
} from "lucide-react";
import { api, type ProjectView, type RecentProject } from "../lib/api";
import { formatDate } from "../lib/format";
import { dropSecondClick } from "../lib/secondClick";
import { saidNotOpened, useApp } from "../stores/app";
import { Button, cx } from "../components/ui/primitives";
import { Wordmark } from "../components/Brand";
import { EntryName } from "../components/EntryName";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { Signature } from "../components/Signature";
import { legacyApi, type RecentPlace } from "../lib/legacy/openApi";
import { keepClient, openClient, openExtractedFolder, openPicture } from "./legacy/actions";
import { OpenFromWindowsDialog, SDataTool } from "./legacy/route";
import { SessionOffer } from "./workspace/SessionOffer";

const Knight = lazy(() => import("./Knight"));

function Start({ icon: Icon = AppWindow, tone, title, onClick, children }: { icon?: LucideIcon; tone?: "primary" | "default"; title: string; onClick: () => void; children: string }) {
  if (tone)
    return <Button icon={Icon} tone={tone} className="h-10! gap-2! px-4! [&_svg]:size-[17px]" title={title} onClick={onClick}>{children}</Button>;
  return (
    <button
      type="button"
      title={title}
      onClick={onClick}
      className="group flex min-h-[clamp(38px,5.5cqh,52px)] items-center gap-3 rounded-sm px-2.5 py-1.5 text-left font-medium text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0 focus-visible:bg-bg-3 active:bg-bg-4"
    >
      <Icon size={18} strokeWidth={1.65} className="shrink-0 text-text-2 group-hover:text-gold group-focus-visible:text-gold" />
      {children}
      <ArrowUpRight size={15} className="ml-auto shrink-0 text-text-3 transition-transform group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-gold" />
    </button>
  );
}

type StudioStartProps = {
  recent: RecentProject[];
  places: RecentPlace[];
  loading: boolean;
  unavailable: boolean;
  open: (dir: string, name: string) => Promise<void>;
  setFromWindows: (on: boolean) => void;
  setSDataTool: (on: boolean) => void;
};

function StudioStart({ recent, places, loading, unavailable, open, setFromWindows, setSDataTool }: StudioStartProps) {
  const [filter, setFilter] = useState("");
  const query = filter.trim().toLowerCase();
  const projects = recent.filter(r => `${r.name} ${r.dir}`.toLowerCase().includes(query));
  const clients = places.filter(p => `${p.name} ${p.path}`.toLowerCase().includes(query));
  const searching = recent.length + places.length > 5;
  const empty = !loading && !unavailable && !recent.length && !places.length;
  const heading = "mb-2 flex min-h-8 items-center text-[18px] font-semibold tracking-[-.025em] text-text-0";
  const item = "group flex w-full min-w-0 flex-1 items-center gap-3 rounded-sm px-2.5 py-[clamp(7px,1.2cqh,14px)] text-left transition-colors hover:bg-bg-3 focus-visible:bg-bg-3";
  const listIcon = "shrink-0 text-text-2 group-hover:text-gold group-focus-visible:text-gold";
  return (
    <div className="h-full overflow-y-auto bg-bg-0 [container-type:size]">
      <div className="studio-hero relative isolate overflow-hidden border-b border-line">
        <div className="relative mx-auto flex min-h-[clamp(256px,36cqh,390px)] max-w-[1440px] items-center px-[clamp(26px,4.5cqw,72px)] py-[clamp(22px,3cqh,42px)]">
          <Signature />
          <div className="absolute -inset-y-[6%] right-0 w-[31%] [&_button]:bottom-[calc(6%+12px)]">
            <ErrorBoundary fallback={null}>
              <Suspense fallback={null}>
                <Knight />
              </Suspense>
            </ErrorBoundary>
          </div>
          <div className="relative w-[51%]">
            <div role="img" aria-label="Data Studio">
              <Wordmark className="w-[clamp(280px,32cqw,465px)]" />
            </div>
            <h1 className="mt-[clamp(18px,2.7cqh,30px)] text-[clamp(20px,2.08cqw,32px)] leading-tight font-semibold tracking-[-.036em] text-balance text-text-0">{"Your game's data, opened and edited."}</h1>
            <p className="mt-2 max-w-[52ch] text-pretty text-[clamp(14px,1.2cqw,17px)] leading-normal text-text-2">{"Open a client or a table file, change what you need, and save it back. Nothing is written until you save."}</p>
            <div className="mt-[clamp(16px,2.8cqh,32px)] flex flex-wrap items-center gap-2.5">
              <Start icon={FileSpreadsheet} tone="primary" title="Choose Item.SData or another client table on disk" onClick={() => void useApp.getState().openTableFile()}>Open a table file</Start>
              <Start icon={Image} tone="default" title="Inspect or convert an image or texture." onClick={() => void openPicture()}>Open a picture…</Start>
            </div>
          </div>
        </div>
      </div>
      <div className="mx-auto grid max-w-[1440px] grid-cols-[minmax(320px,0.76fr)_minmax(0,1.24fr)] items-start gap-x-[clamp(32px,6cqw,100px)] gap-y-7 px-[clamp(26px,4.5cqw,72px)] pt-[clamp(18px,4cqh,52px)] pb-4 [@container(width<760px)]:grid-cols-1">
        <SessionOffer />
        <section>
          <h2 className={heading}>Files and tools</h2>
          <div className="-mx-2.5 flex flex-col">
            <Start icon={Folder} title="Open an old client's extracted Data folder without a project. Save writes changes to the folder and keeps the old files in the studio's own folder." onClick={() => void openExtractedFolder()}>Open an extracted folder…</Start>
            <Start icon={Archive} title="An old Shaiya client's data.sah or data.saf. It opens without a project: what you change waits for Save, which writes it into the client." onClick={() => void openClient()}>Open a client archive…</Start>
            <Start title="A double click on a .sah or .patch in Windows opens it in the studio. Off until you turn it on. This applies to this Windows user only." onClick={() => setFromWindows(true)}>Open .sah and .patch from Windows…</Start>
            <Start icon={FileLock2} title="Write a new .SData file beside the original, leaving the original unchanged." onClick={() => setSDataTool(true)}>Encrypt or decrypt an SData…</Start>
          </div>
        </section>
        <section className="min-w-0" aria-label="Recent work" aria-busy={loading}>
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line">
            <h2 className={heading}>Recent projects</h2>
            {searching && (
              <label className="mb-2 flex h-8 items-center gap-2 rounded-sm border border-line bg-bg-2 px-2 text-text-2 focus-within:border-gold">
                <Search size={14} />
                <input type="search" className="w-36 bg-transparent text-xs text-text-0 outline-none placeholder:text-text-2" aria-label="Filter recent projects and clients" placeholder="Filter recent…" value={filter} onChange={e => setFilter(e.target.value)} />
              </label>
            )}
          </div>
          {unavailable && <p role="status" className="my-3 text-xs text-warn">Some recent entries could not be loaded. You can still open files directly.</p>}
          {loading ? <p className="py-3 text-sm text-text-2">Loading recent work…</p> : projects.length === 0 ? (
            <p className="py-3 text-sm text-text-2">{query ? "No matching projects." : "Projects you open appear here."}</p>
          ) : (
            <ul className="-mx-2.5 divide-y divide-line">
              {projects.map(r => (
                <li key={r.dir}>
                  <button type="button" title={r.dir} onClick={() => (dropSecondClick(), void open(r.dir, r.name))} className={item}>
                    <Layers size={19} strokeWidth={1.6} className={listIcon} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate font-medium text-text-0">{r.name}</span>
                      <EntryName name={r.dir} className="mt-0.5 text-2xs text-text-2" />
                    </span>
                    <span className="shrink-0 text-2xs tabular-nums text-text-2">{formatDate(r.openedMs)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {places.length > 0 && (
            <>
              <h2 className={cx(heading, "mt-[clamp(16px,3cqh,36px)] border-b border-line pb-2")}>Recent clients and extracted folders</h2>
              {clients.length === 0 && <p className="py-2 text-sm text-text-2">No matching clients or folders.</p>}
              <ul className="-mx-2.5 divide-y divide-line">
                {clients.map((p: RecentPlace & { kept?: string | null }) => (
                  <li key={p.id} className="flex items-center gap-1">
                    <button type="button" title={p.path} onClick={() => (dropSecondClick(), void (p.kind === "folder" ? openExtractedFolder : openClient)(p.path))} className={item}>
                      {p.kind === "folder" ? <Folder size={19} className={listIcon} /> : <FileArchive size={19} className={listIcon} />}
                      <span className="min-w-0 flex-1">
                        <span className={cx("block truncate font-medium", p.gone ? "text-text-2" : "text-text-0")}>{p.name}</span>
                        {p.gone ? <span className="block text-2xs text-err">{p.gone}</span> : <EntryName name={p.path} className="mt-0.5 text-2xs text-text-2" />}
                        {p.kept && <span className="block truncate text-2xs text-text-2">Kept as a project in {p.kept}</span>}
                      </span>
                      <span className="shrink-0 text-2xs tabular-nums text-text-2">{formatDate(p.openedMs)}</span>
                    </button>
                    {p.kind === "client" && !p.gone && !p.kept && (
                      <Button tone="ghost" title="Move this client's change list and settings to a project you can open from Recent projects. The client's own files are not touched." onClick={() => void keepClient(p.path)}>
                        Keep as a project…
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
            </>
          )}
          <div className={cx("mt-[clamp(16px,3cqh,36px)] flex items-center gap-3 rounded-md border border-dashed border-line-strong px-4 text-text-2",
            empty ? "flex-col justify-center bg-[radial-gradient(ellipse_at_50%_110%,var(--tint),transparent_75%)] py-[clamp(22px,5cqh,60px)] text-center" : "py-3 text-xs")}>
            {empty ? (
              <>
                <svg width="96" height="66" viewBox="0 0 96 66" fill="none" aria-hidden="true">
                  {[28, 15, 2].map((y, i) => (
                    <path key={y} transform={`translate(0 ${y})`} d="M6 17 46 1Q48 0 50 1L90 17Q92 18 90 19L50 35Q48 36 46 35L6 19Q4 18 6 17Z"
                      fill="var(--color-bg-1)" stroke={i === 2 ? "var(--background-color-gold)" : "var(--color-text-3)"} strokeWidth="1.3"/>
                  ))}
                  <path d="m35 18 13 5 13-5m-13 4V7" stroke="var(--background-color-gold)" strokeWidth="1.7" strokeLinejoin="round" />
                </svg>
                <p className="text-base font-semibold text-text-0">Drop a file anywhere to open it</p>
                <p className="text-sm text-text-2">Tables, images, data.sah and data.saf</p>
              </>
            ) : (
              <><MousePointer2 size={17} className="shrink-0" />Drop a table, image, data.sah or data.saf anywhere in this window to open it.</>
            )}
          </div>
        </section>
      </div>
    </div>
  );
}

export default function Welcome() {
  const switchProject = useApp((s) => s.switchProject);
  const [recent, setRecent] = useState<RecentProject[]>([]);
  const [places, setPlaces] = useState<RecentPlace[]>([]);
  const [loading, setLoading] = useState(true);
  const [unavailable, setUnavailable] = useState(false);
  const [sdataTool, setSDataTool] = useState(false);
  const [fromWindows, setFromWindows] = useState(false);

  useEffect(() => {
    void Promise.all([
      api.projectRecent().then(setRecent).catch(() => setUnavailable(true)),
      legacyApi.places().then(setPlaces).catch(() => setUnavailable(true)),
    ]).then(() => setLoading(false));
  }, []);

  const open = async (dir: string, name: string) => {
    try {
      let view!: ProjectView;
      // Asked first: a project's opening closes the tabs of files opened from a client, with what they hold.
      if (!(await switchProject(async () => (view = await api.projectOpen(dir)), undefined, true))) return;
      // A project brings its client's tab to the front, with the list kept in the project.
      const sah = view.manifest.archives[0];
      if (sah) await openClient(sah);
    } catch (e) {
      saidNotOpened(name, e);
    }
  };

  const dialogs = (
    <>
      {sdataTool && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <SDataTool onClose={() => setSDataTool(false)} />
        </Suspense>
      )}
      {fromWindows && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <OpenFromWindowsDialog onClose={() => setFromWindows(false)} />
        </Suspense>
      )}
    </>
  );

  return (
    <>
      <StudioStart recent={recent} places={places} open={open} loading={loading} unavailable={unavailable} setFromWindows={setFromWindows} setSDataTool={setSDataTool} />
      {dialogs}
    </>
  );
}
