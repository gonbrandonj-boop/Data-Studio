// Home's offer to open the documents of the run before again, where they stood (lastSession.ts). One press opens
// them; nothing opens by itself, since an open client holds its files. It says what cannot come back, how far the
// opening is, and what stayed closed with its reason, which stays on offer until it opens or is dismissed.
import { History } from "lucide-react";
import { Button } from "../../components/ui/primitives";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { clientName, homeOf, sessionLine, sessionName, sessionWords, SESSION_MOST, type Kept } from "./lastSession";

/** The documents by the client they are of, in their order: "Aurora: Item.SData, Monster.SData". */
function byClient(docs: readonly Kept[]): string[] {
  const groups = new Map<string, { name: string; docs: string[] }>();
  for (const d of docs) {
    const home = homeOf(d);
    const key = (home ?? "").toLowerCase();
    const folder = d.kind === "client" ? d.folder : "folder" in d && d.folder;
    const group = groups.get(key) ?? { name: home === null ? "" : clientName(home, folder), docs: [] };
    if (d.kind !== "client") group.docs.push(sessionName(d));
    groups.set(key, group);
  }
  return [...groups.values()].map((g) => (g.name ? (g.docs.length ? `${g.name}: ${g.docs.join(", ")}` : g.name) : g.docs.join(", "))).filter(Boolean);
}

/** What stayed closed, the ones with one reason together, in their order. */
function reasons(docs: readonly Kept[]): { why: string; docs: Kept[] }[] {
  const groups = new Map<string, Kept[]>();
  for (const d of docs) groups.set(d.why ?? "", [...(groups.get(d.why ?? "") ?? []), d]);
  return [...groups].map(([why, of]) => ({ why, docs: of }));
}

/** The same in one line: "a, b (why); c (why)". */
const byReason = (docs: readonly Kept[]): string => reasons(docs).map((g) => `${g.docs.map(sessionName).join(", ")} (${g.why})`).join("; ");

export function SessionOffer() {
  const session = useApp((s) => s.lastSession);
  const going = useApp((s) => s.reopening);
  const { docs, lost, more } = session;
  if (!docs.length && !lost.length && !going) return null;
  const busy = going !== null;
  // After a try, what is on offer is what stayed closed, each with why. Beside documents that were not asked for yet,
  // the ones that stayed closed say why all the same.
  const closed = docs.filter((d) => d.why);
  const left = docs.length > 0 && closed.length === docs.length;
  const reopen = async () => {
    const { toast } = useApp.getState();
    // Said at once, before the opener is loaded: a second press finds a reopening running, and starts none.
    if (useApp.getState().reopening) return;
    useApp.setState({ reopening: { done: 0, of: docs.length, name: "", stop: false } });
    // What the offer said cannot come back is said again at the end: the offer is gone by then.
    const not = [...(more > 0 ? [`${more === 1 ? "1 more document that was" : `${more} more documents that were`} open (the offer holds ${SESSION_MOST} at most)`] : []), ...lost];
    const also = not.length ? ` Not among them: ${not.join("; ")}.` : "";
    try {
      const { restoreWorkspace } = await import("../session/restore");
      const done = await restoreWorkspace(session);
      if (done === null) return;
      const stood = `open again, where ${done.opened === 1 ? "it" : "they"} stood`;
      if (done.left.length > 0) toast("warn", `${done.opened} of ${done.opened + done.left.length} documents are open again. Still closed: ${byReason(done.left)}. Home keeps them on offer.${also}`, "message");
      else if (also) toast("warn", `${done.opened === 1 ? "1 document is" : `${done.opened} documents are`} ${stood}.${also}`, "message");
      else toast("ok", `${done.opened === 1 ? "The document is" : `All ${done.opened} documents are`} ${stood}`);
    } catch (e) {
      // The opener itself did not load or run: nothing is taken off the offer.
      useApp.setState({ reopening: null });
      toast("error", `The documents were not all opened again: ${errorMessage(e)}. Home keeps the rest on offer.`, "message");
    }
  };
  const stop = () => useApp.setState((s) => (s.reopening ? { reopening: { ...s.reopening, stop: true } } : {}));
  return (
    <section aria-label="Where you left off" aria-busy={busy} className="col-span-full flex min-w-0 items-start gap-3 rounded-md border border-line bg-bg-1 px-4 py-3">
      <History size={18} className="mt-0.5 shrink-0 text-gold" aria-hidden />
      <div className="min-w-0 flex-1">
        <h2 className="text-sm font-semibold text-text-0">
          {left ? `Still closed: ${docs.length === 1 ? "1 document" : `${docs.length} documents`}` : docs.length ? `Where you left off: ${sessionWords(session)}` : "Where you left off"}
        </h2>
        {busy && (
          <p role="status" className="text-xs text-text-1">
            {going.stop ? "Stopping after this one…" : `Opening ${Math.min(going.done + 1, going.of)} of ${going.of}${going.name ? `: ${going.name}` : ""}…`}
          </p>
        )}
        {!busy && !left && closed.length > 0 && <p className="mt-1 text-xs text-text-1">{closed.length === 1 ? "1 of them did not open when it was asked for:" : `${closed.length} of them did not open when they were asked for:`}</p>}
        {!busy && closed.length > 0 && (
          <ul className="mt-1 flex max-h-40 flex-col gap-1 overflow-y-auto text-xs text-text-1" aria-label="Documents that did not open">
            {reasons(closed).map((g) => (
              <li key={g.why} className="break-words" title={g.docs.map(sessionLine).join("\n")}>
                <span className="text-text-0">{g.docs.map(sessionName).join(", ")}</span>: {g.why}
              </li>
            ))}
          </ul>
        )}
        {!busy && !left && docs.length > 0 && (
          <p className="line-clamp-2 text-xs text-text-2" title={docs.map(sessionLine).join("\n")}>
            {byClient(docs).join(" · ")}
          </p>
        )}
        {!busy && more > 0 && <p className="text-xs text-warn">{more === 1 ? "1 more document was" : `${more} more documents were`} open and {more === 1 ? "is" : "are"} not in this list: it holds {SESSION_MOST} at most.</p>}
        {!busy && lost.map((line, i) => <p key={i} className="truncate text-xs text-warn" title={line}>Cannot come back: {line}</p>)}
      </div>
      {busy ? (
        <Button tone="ghost" disabled={going.stop} title="Leaves the rest closed and keeps it on offer here" onClick={stop}>
          Stop
        </Button>
      ) : (
        <>
          {docs.length > 0 && (
            <Button tone="primary" title={left ? "Tries the ones that stayed closed again" : "Opens them where they stood: the areas, the order of the tabs, the pins and the tab in front"} onClick={() => void reopen()}>
              {left ? "Try again" : "Reopen"}
            </Button>
          )}
          <Button tone="ghost" title="Leaves them closed and takes this offer away" onClick={() => useApp.getState().dismissSession()}>
            Dismiss
          </Button>
        </>
      )}
    </section>
  );
}
