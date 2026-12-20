// One item of the Content Browser: in a grid its picture over its name, in a list one line with what is known of it.
// It is dragged into the view, or clicked (chosen, then a click on the ground places it); its star is beside it.

import { useEffect, useRef, useState } from "react";
import { Star } from "lucide-react";
import { formatCount } from "../../../lib/format";
import { cx, IconButton } from "../../../components/ui/primitives";
import { DRAG_TYPE, endDrag, startDrag } from "./usePlace";
import { folderOf, leafOf, type View } from "./browse";
import { mapsWords, type Item, type Kind } from "./library";
import { THUMB, thumbnail } from "./thumbs";

/** A model's picture, drawn once it is shown; `size`: its side on the screen, in pixels. */
export function Thumb({ archiveId, entry, size }: { archiveId: number; entry: number | null; size: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [url, setUrl] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    const box = ref.current;
    if (!box || entry === null) return;
    let live = true;
    const seen = new IntersectionObserver((at) => {
      if (!at.some((a) => a.isIntersecting)) return;
      seen.disconnect();
      void thumbnail(archiveId, entry).then((u) => live && setUrl(u));
    });
    seen.observe(box);
    return () => ((live = false), seen.disconnect());
  }, [archiveId, entry]);
  return (
    <div ref={ref} aria-hidden className="grid shrink-0 place-items-center overflow-hidden rounded-xs border border-line bg-bg-3 text-2xs text-text-3" style={{ width: size + 2, height: size + 2 }}>
      {url ? <img src={url} alt="" width={size} height={size} draggable={false} /> : url === null ? "—" : null}
    </div>
  );
}

/** The sides of a picture in each view. */
export const PICTURE: Record<View | "narrow", number> = { grid: THUMB, list: 28, narrow: THUMB / 2 + 6 };

export interface ItemTileProps {
  archiveId: number;
  kind: Kind;
  item: Item;
  /** How the panel shows its items; "narrow": the panel that is not docked, a line with a small picture. */
  view: View | "narrow";
  /** The rows of this map that name it. */
  rows: number;
  /** Chosen to be placed by a click on the ground. */
  chosen: boolean;
  /** Shown in the preview. */
  seen: boolean;
  onChoose: () => void;
  starred: boolean;
  onStar: () => void;
}

export function ItemTile({ archiveId, kind, item, view, rows, chosen, seen, onChoose, starred, onStar }: ItemTileProps) {
  const maps = mapsWords(item.maps), here = rows > 0 ? `${formatCount(rows)} on this map` : null, folder = folderOf(item.name);
  const known = [here, maps].filter(Boolean).join(" · ");
  const title = `${item.label}${known ? ` (${known})` : ""}: drag it into the view, or click here and then the ground`;
  const drag = {
    draggable: true,
    onDragStart: (e: React.DragEvent) => (e.dataTransfer.setData(DRAG_TYPE, item.name), (e.dataTransfer.effectAllowed = "copy"), startDrag(kind, item)),
    onDragEnd: endDrag,
  };
  const star = (
    <IconButton icon={Star} label={starred ? `Remove ${item.label} from favorites` : `Add ${item.label} to favorites`} aria-pressed={starred} onClick={onStar} className={cx("h-6! w-6! shrink-0", starred && "text-gold! [&>svg]:fill-current")} />
  );
  const picture = kind.source === "models" && <Thumb archiveId={archiveId} entry={item.entry} size={PICTURE[view]} />;
  if (view === "grid")
    return (
      <li className={cx("relative flex min-w-0 flex-col rounded-xs", seen && "outline outline-1 outline-gold/60")}>
        <button type="button" aria-pressed={chosen} title={title} onClick={onChoose} {...drag} className={cx("flex min-w-0 flex-col items-center gap-1 rounded-xs p-1 text-center hover:bg-bg-3", chosen && "bg-gold/20")}>
          {picture}
          <span className="line-clamp-2 w-full min-w-0 text-2xs leading-tight break-all text-text-1">{leafOf(item.label)}</span>
          {here && <span className="text-2xs text-text-2">{formatCount(rows)} here</span>}
        </button>
        <span className="absolute top-0 right-0">{star}</span>
      </li>
    );
  return (
    <li className={cx("flex min-w-0 items-center gap-0.5 rounded-xs", seen && "outline outline-1 outline-gold/60")}>
      <button type="button" aria-pressed={chosen} title={title} onClick={onChoose} {...drag} className={cx("flex min-w-0 flex-1 items-center gap-2 rounded-xs px-1 py-0.5 text-left hover:bg-bg-3", chosen && "bg-gold/20")}>
        {picture}
        {view === "list" ? (
          <>
            <span className="min-w-0 flex-[3] truncate">{leafOf(item.label)}</span>
            <span className="min-w-0 flex-[2] truncate text-2xs text-text-2">{folder || (kind.folder ? "—" : "")}</span>
            <span className="w-24 shrink-0 text-right text-2xs text-text-2 tabular">{here ?? "not on this map"}</span>
            <span className="w-20 shrink-0 text-right text-2xs text-text-2 tabular">{maps ?? ""}</span>
          </>
        ) : (
          <>
            <span className="min-w-0 flex-1 truncate">{item.label}</span>
            <span className="shrink-0 text-2xs text-text-2">{known}</span>
          </>
        )}
      </button>
      {/* Beside the item, not in it: a button holds no button. */}
      {star}
    </li>
  );
}
