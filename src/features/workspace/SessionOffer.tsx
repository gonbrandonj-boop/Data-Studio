// Home's offer to open the tabs of the run before again (lastSession.ts). One press opens them; nothing opens by
// itself, since an open client holds its files.
import { useState } from "react";
import { History } from "lucide-react";
import { Button } from "../../components/ui/primitives";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { sessionName, sessionWords } from "./lastSession";

export function SessionOffer() {
  const tabs = useApp((s) => s.lastSession);
  const [busy, setBusy] = useState(false);
  if (!tabs.length) return null;
  const reopen = async () => {
    setBusy(true);
    const { toast, dismissSession } = useApp.getState();
    try {
      const { restoreSession } = await import("./restoreSession");
      await restoreSession(tabs);
      dismissSession();
    } catch (e) {
      toast("error", `The tabs were not opened again: ${errorMessage(e)}. Open them from the lists below.`, "message");
      setBusy(false);
    }
  };
  return (
    <section aria-label="Where you left off" aria-busy={busy} className="col-span-full flex min-w-0 items-center gap-3 rounded-md border border-line bg-bg-1 px-4 py-3">
      <History size={18} className="shrink-0 text-gold" aria-hidden />
      <div className="min-w-0 flex-1">
        <h2 className="text-sm font-semibold text-text-0">Where you left off: {sessionWords(tabs)}</h2>
        <p className="truncate text-xs text-text-2" title={tabs.map((t) => (t.kind === "table" ? `${t.client}: ${t.name}` : t.path)).join("\n")}>
          {tabs.map(sessionName).join(" · ")}
        </p>
      </div>
      <Button tone="primary" disabled={busy} onClick={() => void reopen()}>
        {busy ? "Opening…" : "Reopen"}
      </Button>
      <Button tone="ghost" disabled={busy} title="Leaves them closed and takes this offer away" onClick={() => useApp.getState().dismissSession()}>
        Dismiss
      </Button>
    </section>
  );
}
