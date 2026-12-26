import { lazy, Suspense, useEffect, useMemo, useRef } from "react";
import { ArrowDownToLine, Check, CircleAlert, CircleCheck, Clock3, ListChecks, MessageSquareText, Pause, Search, Terminal, X } from "lucide-react";
import { MOST_SAID, saidShown, type SaidLine } from "../messageRules";
import { useApp } from "../../stores/app";
import { api, errorMessage } from "../../lib/api";
import { formatCount, formatTime } from "../../lib/format";
import { useHeld } from "../../lib/useKept";
import { Button, cx, IconButton } from "../ui/primitives";

const LEVEL: Record<string, string> = { error: "text-err", warn: "text-warn", info: "text-info" };

function SessionOutput() {
  const logs = useApp((s) => s.logs);
  const [level, setLevel] = useHeld("output:level", "all");
  const [query, setQuery] = useHeld("output:query", "");
  const [follow, setFollow] = useHeld("output:follow", true);
  const viewport = useRef<HTMLDivElement>(null);
  const shown = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return logs.filter((l) => (level === "all" || level === l.level) && l.message.toLowerCase().includes(needle));
  }, [logs, level, query]);

  useEffect(() => {
    const box = viewport.current;
    if (box && follow) box.scrollTop = box.scrollHeight;
  }, [shown, follow]);

  return (
    <>
      <header className="session-controls">
        <Terminal size={16} />
        <h2>Output</h2>
        <span className="mr-auto text-2xs text-text-2 tabular">{formatCount(shown.length)} / {formatCount(logs.length)}</span>
        <label className="flex h-7 w-[min(23vw,300px)] items-center gap-2 rounded-sm border border-line-strong bg-bg-1 px-2 focus-within:border-gold">
          <Search size={14} className="text-text-3" />
          <input type="search" aria-label="Filter output" placeholder="Filter messages" value={query}
            onChange={(e) => setQuery(e.target.value)} className="min-w-0 flex-1 text-xs outline-none" />
        </label>
        <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs" aria-label="Message level" value={level} onChange={(e) => setLevel(e.target.value)}>
          <option value="all">All levels</option><option value="error">Errors</option><option value="warn">Warnings</option>
          <option value="info">Info</option><option value="debug">Debug</option><option value="trace">Trace</option>
        </select>
        <IconButton icon={follow ? Pause : ArrowDownToLine} label={follow ? "Pause auto-scroll" : "Follow new messages"} onClick={() => setFollow(!follow)} />
      </header>
      <div ref={viewport} data-selectable onWheel={(e) => { if (e.deltaY < 0) setFollow(false); }}
        className="min-h-0 flex-1 overflow-auto px-3 py-1 font-mono text-2xs leading-relaxed">
        {!shown.length && <div className="flex h-full items-center justify-center gap-2 font-sans text-sm text-text-2">
          {logs.length ? <>No matching messages <Button tone="ghost" onClick={() => { setLevel("all"); setQuery(""); }}>Clear filters</Button></> : "No output yet."}
        </div>}
        {shown.map((l) => (
          <div key={l.seq} className="grid grid-cols-[9ch_6ch_1fr] gap-3 py-0.5 hover:bg-bg-3">
            <span className="text-text-3">{formatTime(l.timestampMs)}</span>
            <span className={cx("uppercase", LEVEL[l.level] ?? "text-text-3")}>{l.level}</span>
            <span className="min-w-0 whitespace-pre-wrap text-text-1 [overflow-wrap:anywhere]">{l.message}</span>
          </div>
        ))}
      </div>
    </>
  );
}

function SessionJobs() {
  const jobs = useApp((s) => s.jobs);
  const toast = useApp((s) => s.toast);
  const [active, setActive] = useHeld("jobs:running", false);
  const list = Object.values(jobs).filter((j) => !active || !j.finished).sort((a, b) => b.startedMs - a.startedMs);
  return (
    <>
      <header className="session-controls">
        <ListChecks size={16} />
        <h2>Jobs</h2>
        <span className="mr-auto text-2xs text-text-2 tabular">{formatCount(list.length)}</span>
        <button type="button" aria-pressed={active} onClick={() => setActive(!active)} className="flex h-7 items-center gap-2 rounded-sm px-2 text-xs text-text-2 hover:bg-bg-3">
          {active && <Check size={14} />} Running only
        </button>
      </header>
      <div className="min-h-0 flex-1 overflow-auto px-3">
        {!list.length && <div className="flex h-full items-center justify-center text-sm text-text-2">{active ? "No running jobs." : "No jobs have run in this session."}</div>}
        {list.map((j) => {
          const end = j.finished;
          const pct = end?.ok && !end.cancelled ? 100 : j.total > 0 ? Math.max(0, Math.min(100, Math.round(j.done * 100 / j.total))) : 0;
          const status = !end ? "Running" : end.cancelled ? "Cancelled" : end.ok ? "Complete" : "Failed";
          const Icon = !end ? Clock3 : end.cancelled ? X : end.ok ? CircleCheck : CircleAlert;
          const tone = !end ? "text-gold" : end.cancelled ? "text-text-2" : end.ok ? "text-ok" : "text-err";
          return (
            <div key={j.jobId} className="grid grid-cols-[1fr_minmax(116px,22%)_1fr_auto] items-center gap-4 border-b border-line py-2.5 text-xs">
              <span className="truncate font-medium" title={j.label}>{j.label}</span>
              <div className="min-w-0">
                <div className="mb-1 flex items-center justify-between gap-1 text-2xs text-text-2 tabular">
                  <span className="truncate">{formatCount(j.done)}{j.total > 0 && " / " + formatCount(j.total)}</span>
                  {j.total > 0 && <span>{pct}%</span>}
                </div>
                <div className="h-1 overflow-hidden rounded-full bg-bg-4"><div className={cx("h-full rounded-full bg-current", tone)} style={{ width: pct + "%" }} /></div>
              </div>
              <div className="min-w-0">
                <span className={cx("flex items-center gap-1.5 font-medium", tone)}><Icon size={13} />{status}</span>
                {end?.message && <span data-selectable className="block break-words text-text-2">{end.message}</span>}
              </div>
              {!end && <Button tone="ghost" className="text-err" onClick={() => void api.jobCancel(j.jobId).catch((e) => toast("error", errorMessage(e)))}>Cancel</Button>}
            </div>
          );
        })}
      </div>
    </>
  );
}

const SAID_TONE: Record<SaidLine["tone"], { word: string; className: string }> = {
  info: { word: "Note", className: "text-info" },
  ok: { word: "Done", className: "text-ok" },
  warn: { word: "Warning", className: "text-warn" },
  error: { word: "Error", className: "text-err" },
};

/** Every message of this run, newest first: one that left the screen, or was pushed out by newer ones, is read here. */
function SessionSaid() {
  const said = useApp((s) => s.said);
  const [problems, setProblems] = useHeld("said:problems", false);
  const shown = useMemo(() => saidShown(said, problems), [said, problems]);
  return (
    <>
      <header className="session-controls">
        <MessageSquareText size={16} />
        <h2>Messages</h2>
        <span className="mr-auto text-2xs text-text-2 tabular">{formatCount(shown.length)} / {formatCount(said.length)}{said.length >= MOST_SAID && `, the newest ${MOST_SAID}`}</span>
        <button type="button" aria-pressed={problems} onClick={() => setProblems(!problems)} className="flex h-7 items-center gap-2 rounded-sm px-2 text-xs text-text-2 hover:bg-bg-3">
          {problems && <Check size={14} />} Warnings and errors only
        </button>
      </header>
      <div data-selectable className="min-h-0 flex-1 overflow-auto px-3 py-1 text-xs leading-relaxed">
        {!shown.length && <div className="flex h-full items-center justify-center text-sm text-text-2">{said.length ? "No warnings or errors were said." : "Nothing was said yet. Every message that appears at the corner is kept here until the studio closes."}</div>}
        {shown.map((l) => (
          <div key={l.id} className="grid grid-cols-[9ch_8ch_1fr] gap-3 py-0.5 hover:bg-bg-3">
            <span className="font-mono text-2xs text-text-3">{formatTime(l.at)}</span>
            <span className={cx("text-2xs font-semibold uppercase", SAID_TONE[l.tone].className)}>{SAID_TONE[l.tone].word}</span>
            <span className="min-w-0 whitespace-pre-wrap text-text-1 [overflow-wrap:anywhere]">{l.text}</span>
          </div>
        ))}
      </div>
    </>
  );
}

// The Shelf is a client's items, not the session's own lines: it is read only once it is asked for.
const Shelf = lazy(() => import("../../features/shelf/Shelf"));
const PANEL_LABEL = { logs: "Session output", jobs: "Session jobs", said: "Messages of this session", shelf: "Shelf: the items of the client in front" } as const;

export default function SessionPanel({ tab }: { tab: "logs" | "jobs" | "said" | "shelf" }) {
  return (
    <section aria-label={PANEL_LABEL[tab]} className="flex h-[clamp(156px,26vh,380px)] flex-col text-text-0">
      {tab === "logs" ? <SessionOutput /> : tab === "jobs" ? <SessionJobs /> : tab === "said" ? <SessionSaid /> : <Suspense fallback={<p aria-busy="true" className="p-4 text-sm text-text-2">Loading…</p>}><Shelf /></Suspense>}
    </section>
  );
}
