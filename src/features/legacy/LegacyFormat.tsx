// The Inspector's Format for an old client's entry: its exact format, named by the reader
// that opens it, comes first with the badge of that form; a copy staged in the change list is the one named, data.saf's
// form below it; the kind's general line stays last, smaller. Loaded on first use: the startup chunk keeps its room.

import { useEffect, useState, type ReactNode } from "react";
import { errorMessage, type EntryDetail } from "../../lib/api";
import { exactFormat, type Exact } from "../../lib/legacy/exactApi";
import { Badge, SupportBadge } from "../../components/ui/primitives";

/** How long a selection stays before its exact format is asked: arrowing through a folder of tables reads only where it
 *  stops. */
const SETTLE_MS = 250;

export default function LegacyFormat({ archiveId, detail, general }: { archiveId: number; detail: EntryDetail; general: ReactNode }) {
  // undefined while it is asked, null for a kind no reader names.
  const [exact, setExact] = useState<Exact | null | undefined>(undefined);
  useEffect(() => {
    setExact(undefined);
    let live = true;
    const asked = setTimeout(() => {
      exactFormat(archiveId, { entry: detail.index })
        .then((e) => live && setExact(e))
        .catch((e) => live && setExact({ name: "Its exact format could not be read", support: null, why: errorMessage(e), saf: null }));
    }, SETTLE_MS);
    return () => {
      live = false;
      clearTimeout(asked);
    };
  }, [archiveId, detail]);

  if (exact === null) return <>{general}</>;
  const { format } = detail;
  return (
    <>
      <div className="mb-1 flex flex-wrap items-center gap-1.5" aria-busy={exact === undefined}>
        <span className="text-sm text-text-0" data-selectable>
          {exact ? exact.name : "Reading its exact format…"}
        </span>
        {exact && <SupportBadge level={exact.support ?? format.support} />}
      </div>
      {exact?.why && <div className="mb-1 text-2xs text-text-2" data-selectable>{exact.why}</div>}
      {exact?.saf && <div className="mb-1 text-2xs text-text-2" data-selectable>In data.saf until the client is saved: {exact.saf}</div>}
      <div className="mb-1 flex flex-wrap items-center gap-1.5">
        <span className="text-2xs text-text-2">{format.label}</span>
        {format.magic_ok === true && <Badge tone="ok">Magic OK</Badge>}
        {format.magic_ok === false && <Badge tone="err">Magic mismatch</Badge>}
      </div>
    </>
  );
}
