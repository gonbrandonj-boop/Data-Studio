// The Content Browser's side for the item last clicked: what it is and where it is used (the rows of this map that
// name it, which a button chooses; the client's maps that name it), the replacing of rows with it (the rows chosen
// on the map, or every row that names another file of its kind), and, for a model, its preview. Replacing is one
// step of the tab's edits, written by the file's name (replace.ts).

import { lazy, Suspense, useEffect, useMemo, useState } from "react";
import { MousePointerClick, Replace, Map as MapIcon } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { libraryApi } from "../../../lib/legacy/libraryApi";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { Button, cx } from "../../../components/ui/primitives";
import type { MapSel, WorldDoc } from "../../world/mapModel";
import { leafOf, namedHere, rowsNaming } from "./browse";
import { mapsWords, type Item, type Kind } from "./library";
import { replaceOps, withOps } from "./replace";

const AssetPreview = lazy(() => import("./AssetPreview"));

/** The page's hands on the map, for what the side does to it. */
export interface MapActs {
  /** The client's rows chosen on the map now. */
  picks: readonly MapSel[];
  /** Chooses these rows, and no others. */
  take: (rows: MapSel[]) => void;
  /** One step of the tab's edits, said as `about` when it is written; false when it was refused (and said). */
  write: (next: (d: MapDraft) => MapDraft, about: string) => Promise<boolean>;
}

export interface ItemSideProps {
  archiveId: number;
  kind: Kind;
  item: Item;
  doc: WorldDoc | null;
  /** The SHA-256 of the client's map as the page read it: the reading an edit is made on. */
  read: string;
  acts?: MapActs;
  say: (words: string) => void;
}

const plural = (n: number, one: string, many = `${one}s`) => `${formatCount(n)} ${n === 1 ? one : many}`;
/** A world file's map as the client names it: `world\18.wld` is map 18. */
const mapOf = (file: string) => /(\d+)\.wld$/i.exec(file)?.[1] ?? file;

export function ItemSide({ archiveId, kind, item, doc, read, acts, say }: ItemSideProps) {
  const path = kind.folder ? `${kind.folder}\\${item.name}` : item.label, label = leafOf(item.label);
  const mine = useMemo(() => (doc ? rowsNaming(doc, kind, item.name) : []), [doc, kind, item.name]);
  // The rows chosen on the map that are of this kind and name another file.
  const chosen = useMemo(() => (acts?.picks ?? []).filter((p) => p.layer === kind.layer).map((p) => p.row), [acts?.picks, kind]);
  const forChosen = useMemo(() => (doc ? replaceOps(doc, kind, chosen, item.name) : null), [doc, kind, chosen, item.name]);
  const others = useMemo(() => (doc ? namedHere(doc, kind).filter((n) => n.name.toLowerCase() !== item.name.toLowerCase()) : []), [doc, kind, item.name]);
  const [from, setFrom] = useState("");
  const other = others.find((o) => o.name === from) ?? null;
  useEffect(() => setFrom(""), [kind, item.name]);

  const [maps, setMaps] = useState<{ of: string; files: string[] | null; problem: string | null } | null>(null);
  const of = `${archiveId}:${kind.list}:${item.name.toLowerCase()}`;
  const askMaps = () =>
    void libraryApi.maps(archiveId, kind.list, item.name).then((files) => setMaps({ of, files, problem: null }), (e: unknown) => setMaps({ of, files: null, problem: errorMessage(e) }));
  const mapsNow = maps?.of === of ? maps : null;

  const replace = async (rows: readonly number[], about: (n: number) => string) => {
    if (!doc || !acts) return;
    const made = replaceOps(doc, kind, rows, item.name);
    if (made.ops.length === 0) return say(made.same ? `${made.same === 1 ? "That row names" : "Those rows name"} ${label} already: nothing changed` : "No row to replace was found: nothing changed");
    if (await acts.write(withOps(read, made.ops), about(made.rows))) setFrom("");
  };

  const previewed = kind.source === "models" && item.entry !== null;
  /** What the item is and what is done with it: beside the picture when it has one. */
  const about = (
    <>
      <div>
        <p className="truncate text-xs font-semibold text-text-0" title={path}>{label}</p>
        <p className="text-2xs break-all text-text-2">{[path, mine.length ? `${plural(mine.length, "row")} on this map` : "not on this map", mapsWords(item.maps)].filter(Boolean).join(" · ")}</p>
      </div>
      {acts && doc && (
        <div role="group" aria-label={`References to ${label} and replacing with it`} className="flex flex-col gap-1">
          <div className="flex flex-wrap items-center gap-1">
            <Button tone="ghost" icon={MousePointerClick} disabled={mine.length === 0} onClick={() => acts.take(mine)} title="Find all references on this map: chooses every row that names this file, in the view and in the list of placed things">
              Choose its {plural(mine.length, "row")}
            </Button>
            {kind.source !== "sequences" && (
              <Button tone="ghost" icon={MapIcon} onClick={askMaps} title="Find all references in the client: the maps whose world file names this file">
                Maps that name it
              </Button>
            )}
            <Button
              tone="ghost" icon={Replace} disabled={!forChosen || forChosen.rows === 0}
              onClick={() => void replace(chosen, (n) => `${plural(n, "chosen row")} now ${n === 1 ? "names" : "name"} ${label}`)}
              title={`Replace selected: the rows chosen on the map that are ${kind.label.toLowerCase()} name this file instead. Where each stands, how it is turned and its other values stay. One step, whatever files they named: Undo takes it back`}
            >
              Replace the {plural(forChosen?.rows ?? 0, "chosen row")} with this
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-1">
            <label className="flex min-w-0 items-center gap-1 text-2xs text-text-2">
              Replace every
              <select aria-label="The file every row of which is replaced" value={from} onChange={(e) => setFrom(e.target.value)} className="h-6 max-w-44 min-w-0 rounded-sm border border-line bg-bg-0 px-1 text-xs text-text-0">
                <option value="">a file this map names…</option>
                {others.map((o) => (
                  <option key={o.name} value={o.name}>{o.name} ({formatCount(o.rows)})</option>
                ))}
              </select>
              with this
            </label>
            <Button
              tone="ghost" icon={Replace} disabled={!other}
              onClick={() => other && void replace(rowsNaming(doc, kind, other.name).map((r) => r.row), (n) => `${plural(n, "row")} of ${leafOf(other.name)} now ${n === 1 ? "names" : "name"} ${label}`)}
              title="Batch replacement: every row of this map that names the file picked names this file instead. One step: Undo takes it back"
            >
              Replace all {other ? formatCount(other.rows) : ""}
            </Button>
          </div>
        </div>
      )}
      {mapsNow && (
        <p role="status" className="text-2xs text-text-1">
          {mapsNow.problem ? `The client's maps could not be asked: ${mapsNow.problem}` : mapsNow.files!.length === 0 ? "No map of the client names it." : `Named by ${plural(mapsNow.files!.length, "map")} of the client: ${mapsNow.files!.map(mapOf).join(", ")}.`}
        </p>
      )}
    </>
  );
  return (
    <aside aria-label="The item last clicked" className={cx("flex min-h-0 w-[38rem] max-w-[50%] shrink-0 flex-col gap-1.5 border-l border-line pl-2", !previewed && "overflow-y-auto")}>
      {previewed ? (
        <Suspense fallback={<div className="flex flex-col gap-1.5">{about}<p className="text-2xs text-text-2">Loading the preview…</p></div>}>
          <AssetPreview archiveId={archiveId} entry={item.entry!} label={label}>{about}</AssetPreview>
        </Suspense>
      ) : about}
    </aside>
  );
}
