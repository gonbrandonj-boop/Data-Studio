// A row's icon made from its model: the view as it is turned now, the model cut out and see-through around it, put in
// the place of the row's icon in its sheet (icon_sheet.rs). Asked first, with the picture and who else shows the icon:
// a sheet's icon is shared by every row that names it. One change of the sheet in the client's change list.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Camera } from "lucide-react";
import { api, errorMessage, type IconCell, type ItemLook } from "../../lib/api";
import { stageApi, type ClientPart } from "../../lib/legacy/stageApi";
import { VIEW_SIDE } from "../../lib/legacy/iconPicture";
import { useApp } from "../../stores/app";
import { Modal } from "../../components/Modal";
import { Button, IconButton } from "../../components/ui/primitives";
import { iconStyle, inSheet, usersOf } from "../table/icons";
import type { Step } from "../../lib/api";

/** The icon a row shows now, with the rows that share it, and the picture offered for it. */
interface Offer { value: number; cell: IconCell; users: string[]; moreUsers: number; picture: Uint8ClampedArray }

/** The picture at its own size, drawn larger for the eye. */
function Taken({ picture }: { picture: Uint8ClampedArray }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const image = new ImageData(VIEW_SIDE, VIEW_SIDE);
    image.data.set(picture);
    canvas.current?.getContext("2d")?.putImageData(image, 0, 0);
  }, [picture]);
  return <canvas ref={canvas} width={VIEW_SIDE} height={VIEW_SIDE} role="img" aria-label="The model as the icon would show it" className="h-24 w-24 rounded-sm border border-line bg-bg-2" />;
}

/** The icon as this client has it now, its change list's files among them. Read when the question opens, and from
 *  this client: a table's own sprites belong to the table editor last shown, which may be another client's. */
function NowIcon({ archiveId, cell, label }: { archiveId: number; cell: IconCell; label: string }) {
  const [sheet, setSheet] = useState<{ url: string; size: [number, number] } | null>(null);
  const [why, setWhy] = useState<string | null>(null);
  useEffect(() => {
    let url: string | undefined, gone = false;
    import("../../lib/legacy/editApi")
      .then((m) => m.editApi.iconSheet(archiveId, cell))
      .then(async (png) => {
        const blob = new Blob([png], { type: "image/png" });
        const bitmap = await createImageBitmap(blob);
        const size: [number, number] = [bitmap.width, bitmap.height];
        bitmap.close();
        if (gone) return;
        url = URL.createObjectURL(blob);
        setSheet({ url, size });
      })
      .catch((e: unknown) => !gone && setWhy(errorMessage(e)));
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [archiveId, cell]);
  const outside = sheet && !inSheet(cell, sheet.size) ? `interface\\icon\\${cell.file} has no icon there: it ends before this one` : null;
  if (!sheet || outside) return <span title={outside ?? why ?? "loading the icon"} className="inline-block h-8 w-8 shrink-0 rounded-xs bg-bg-3/60" />;
  return <span role="img" aria-label={label} className="inline-block h-8 w-8 shrink-0 rounded-xs border border-line bg-bg-2 bg-no-repeat" style={{ backgroundImage: `url(${sheet.url})`, ...iconStyle(cell, 32, sheet.size) }} />;
}

/** The row a model tab was opened for, and what it drew then: the row's look when it is worn, else its files. */
export interface DrawnRow { tableId: number; list: Step[]; row: number; look?: ItemLook; parts: ClientPart[] }

/** What tells one row's model from another's, whatever body wears it. */
const modelOf = (look: ItemLook | undefined | null, parts: ClientPart[]) => (look ? JSON.stringify(look) : parts.map((p) => p.mesh).join("|"));

/** `button`: the caller draws the button itself (the record stage's "Capture" among its tools); the question then
 *  opens over the whole window, wherever the button stands. */
export function IconFromModel({ archiveId, row, take, button }: { archiveId: number; row: DrawnRow; take: () => Uint8ClampedArray | null; button?: (ask: () => void, busy: boolean) => ReactNode }) {
  const toast = useApp((s) => s.toast);
  const [offer, setOffer] = useState<Offer | null>(null);
  const [busy, setBusy] = useState(false);

  /** The view's picture and the row's icon, asked for together; either missing is said and nothing opens. */
  const ask = async () => {
    if (busy) return;
    const picture = take();
    if (!picture) return toast("warn", "Nothing of the model is drawn in the view: there is no picture to make an icon of.");
    setBusy(true);
    try {
      // The tab knows its row by its place in the table: rows added or removed since would make that another row.
      const now = await stageApi.target(row.tableId, row.list, row.row, []);
      if (modelOf(now.look?.[0], now.parts) !== modelOf(row.look, row.parts))
        return toast("warn", "The table's rows changed since this model was opened: the row in its place draws another model now. Open the row's model again from its table, then make its icon.");
      const icons = await api.tableIconChoices(row.tableId, row.list, row.row, null);
      const shown = icons.choices.find((c) => c.value === icons.current);
      if (!shown) return toast("warn", `This row's icon is ${icons.current}, which is none of its sheet's icons: pick an icon for the row first, then make its picture from the model.`);
      setOffer({ ...shown, picture });
    } catch (e) {
      toast("error", errorMessage(e), "message");
    } finally {
      setBusy(false);
    }
  };

  const put = async () => {
    if (!offer || busy) return;
    setBusy(true);
    try {
      const { editApi, keepChanges, useChanges } = await import("../../lib/legacy/editApi");
      const client = useApp.getState().archives[archiveId]?.client;
      const seen = client ? (useChanges.getState()[archiveId]?.indexSha256 ?? client.indexSha256) : null;
      const did = await editApi.iconFromView(archiveId, offer.cell, VIEW_SIDE, offer.picture, seen);
      keepChanges(did.client);
      toast("ok", [`Icon ${offer.value} is the model's picture now, ${did.width}x${did.height} in ${did.sheet}; the sheet's other icons are untouched. It is in the client's change list until that is saved.`, ...did.notes].join(" "));
      setOffer(null);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      {/* Not disabled while it asks: the question gives the keys back to this button when it closes. */}
      {button ? button(() => void ask(), busy) : <IconButton icon={Camera} label="Make the row's icon from this view" aria-busy={busy} onClick={() => void ask()} />}
      {offer && over(button !== undefined,
        <Modal
          title="The row's icon from this view"
          onClose={() => !busy && setOffer(null)}
          footer={
            <>
              <Button onClick={() => setOffer(null)} disabled={busy}>Cancel</Button>
              <Button tone="primary" onClick={() => void put()} disabled={busy}>Put it in the change list</Button>
            </>
          }
        >
          <div className="flex items-start gap-4">
            <Taken picture={offer.picture} />
            <div className="min-w-0 flex-1 text-xs text-text-1">
              <p className="flex items-center gap-2 text-text-0">
                <NowIcon archiveId={archiveId} cell={offer.cell} label={`Icon ${offer.value} as it is now`} />
                <span>Icon {offer.value} of {offer.cell.file}, as it is now.</span>
              </p>
              <p className="mt-2">{usersOf(offer)}</p>
              <p className="mt-2 text-text-2">The picture is made the size of an icon in its sheet and put in this icon's place; the sheet's other icons are untouched. Turn the model and open this again for another picture.</p>
              <p className="mt-2 text-text-2">It goes to the client's change list: data.sah and data.saf get it when you save the list. How it looks in the game is seen in the game only.</p>
            </div>
          </div>
        </Modal>,
      )}
    </>
  );
}

/** A question asked from inside a sized box (the stage) would be held inside it: it is drawn over the window instead. */
const over = (window: boolean, dialog: ReactNode): ReactNode => (window ? createPortal(dialog, document.body) : dialog);
