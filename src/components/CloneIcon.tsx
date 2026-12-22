// "Clone" in Quick edit, for an item: an icon of its own for the copy (cloneIconRules.ts). Ticked, a free icon of the
// original's sheet gets the original's picture and the copy names it; what the sheet gets is said before anything
// is made.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, ImageOff } from "lucide-react";
import { errorMessage, type IconCell } from "../lib/api";
import { pngSize } from "../features/table/atlases";
import { iconStyle, inSheet } from "../features/table/icons";
import { ICON_SHARED, iconLine, iconOffered, sheetKey, sheetsOf, type IconOffer, type IconPlan, type Offered } from "./cloneIconRules";

const SIZE = 32;

type Sheet = { url: string; size?: [number, number] } | { error: string };

/** The sheets of the offer's two icons, read from the client the offer is of: the form may be open with no table
 *  editor of that client shown, so the editors' own sheets are not the ones to draw. Read again when the sheets are
 *  others or the client's files are (`stamp`), not with every offer that names the same ones. */
function useSheets(offer: IconOffer | null, stamp: string): Record<string, Sheet> {
  const [sheets, setSheets] = useState<Record<string, Sheet>>({});
  const archiveId = offer?.archiveId;
  const wanted = offer ? JSON.stringify(sheetsOf([offer.from, offer.cell])) : "";
  useEffect(() => {
    setSheets({});
    if (archiveId === undefined || !wanted) return;
    let live = true;
    const urls: string[] = [];
    for (const { key, file, fallback } of JSON.parse(wanted) as ReturnType<typeof sheetsOf>) {
      invoke<ArrayBuffer>("legacy_icon_atlas", { archiveId, file, fallback }).then(
        (png) => {
          if (!live) return;
          const url = URL.createObjectURL(new Blob([png], { type: "image/png" }));
          urls.push(url);
          setSheets((s) => ({ ...s, [key]: { url, size: pngSize(png) } }));
        },
        (e: unknown) => live && setSheets((s) => ({ ...s, [key]: { error: errorMessage(e) } })),
      );
    }
    return () => {
      live = false;
      urls.forEach((url) => URL.revokeObjectURL(url));
    };
  }, [archiveId, wanted, stamp]);
  return sheets;
}

/** One icon of its sheet; while the sheet is read, or when it cannot be, a box that says why. */
function Picture({ sheet, cell, label }: { sheet: Sheet | undefined; cell: IconCell; label: string }) {
  const why = !sheet ? "its picture is being read" : "error" in sheet ? sheet.error : !inSheet(cell, sheet.size) ? "the sheet ends before this icon" : null;
  if (why !== null || !sheet || "error" in sheet) {
    return (
      <span role="img" aria-label={`${label}: ${why}`} title={`${label}: ${why}`} className="inline-grid shrink-0 place-items-center rounded-xs bg-bg-3/60 text-text-3" style={{ width: SIZE, height: SIZE }}>
        {sheet && <ImageOff size={16} strokeWidth={1.5} aria-hidden="true" />}
      </span>
    );
  }
  return <span role="img" aria-label={label} title={label} className="inline-block shrink-0 rounded-xs bg-bg-0" style={{ width: SIZE, height: SIZE, backgroundImage: `url(${sheet.url})`, backgroundRepeat: "no-repeat", ...iconStyle(cell, SIZE, sheet.size) }} />;
}

export default function CloneIcon({ offer, ticked, plan, blocked, stamp, onChange }: {
  /** Null: still read. `why`: this row gets no icon of its own. */
  offer: Offered;
  ticked: boolean;
  /** What the table said the copy's icon does; none while the box is not ticked or it is still read. */
  plan: IconPlan | null;
  /** Why the copy cannot be made while the box stays ticked (cloneIconRules.ts `iconBlocked`). */
  blocked: string | null;
  /** Changes when the client's files may hold other pictures: its index, and its staged icon files. */
  stamp: string;
  onChange: (ticked: boolean) => void;
}) {
  const offered = iconOffered(offer) ? offer : null;
  const sheets = useSheets(offered, stamp);
  const box = (
    <label className="flex w-44 shrink-0 items-center gap-1.5">
      <input type="checkbox" checked={ticked} onChange={(e) => onChange(e.target.checked)} />
      <span className="text-text-0">Its own icon</span>
    </label>
  );
  const refused = offer && "why" in offer ? offer.why : null;
  return (
    <fieldset className="flex flex-col gap-1">
      <legend className="text-text-1">Give the copy an icon of its own</legend>
      {!offer && <p className="text-text-2">Reading the original's icon…</p>}
      {refused !== null && !ticked && <p className="break-words text-text-2">{refused}.</p>}
      {offered && <p className="break-words text-text-2">{iconLine(offered)} {ICON_SHARED}</p>}
      {/* One place for the box whatever is beside it: one ticked before the row lost its icon stays, so that it can
          be unticked, and keeps the keyboard. */}
      {(offered || (refused !== null && ticked)) && (
        <div className="flex items-center gap-2">
          {box}
          {offered && (
            <>
              <Picture sheet={sheets[sheetKey(offered.from)]} cell={offered.from} label={`The original's icon ${offered.current}`} />
              <ArrowRight size={14} aria-hidden="true" className="shrink-0 text-text-2" />
              <Picture sheet={sheets[sheetKey(offered.cell)]} cell={offered.cell} label={`Icon ${offered.value} as it is now`} />
            </>
          )}
        </div>
      )}
      {offered && (
        <div role="status">
          {plan && (
            <ul className="list-disc pl-5 text-text-1">
              {plan.lines.map((line) => <li key={line} className="break-words">{line}</li>)}
            </ul>
          )}
        </div>
      )}
      {blocked && offer && <p role="alert" className="break-words text-err">{blocked}</p>}
    </fieldset>
  );
}
