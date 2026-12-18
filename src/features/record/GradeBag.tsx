// What a drop place's grade is: the user's own name and color for it, and, with the old server's database
// connected, the items that have it. Loads in its own chunk.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/api";
import { dbApi } from "../../lib/legacy/dbApi";
import { databasesOf } from "../../lib/legacy/monsterExApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { bagText, gradesDatabase } from "../legacy/dropRules";
import { markOf } from "../table/gradeBags";
import { useGradeNames } from "../table/gradeMarks";
import { GradeName } from "../table/GradeName";
import type { BagItem } from "../table/gradeBags";

/** A client's items by grade, from its own item table, asked once per open client.
 *  shortcut: an item's grade changed in this session shows after the client is opened again; upgrade if that is asked. */
const clientBags = new Map<number, Promise<Map<number, string[]>>>();
function bagsOf(archiveId: number): Promise<Map<number, string[]>> {
  const known = clientBags.get(archiveId);
  if (known) return known;
  const bags = invoke<{ grade: number; items: BagItem[] }[]>("client_grade_bags", { archiveId }).then((list) => new Map(list.map((b) => [b.grade, b.items.map((i) => i.name.trim() || i.key)])));
  bags.catch(() => clientBags.delete(archiveId));
  clientBags.set(archiveId, bags);
  return bags;
}

/** A bag's items as words: the first few names, then how many more. */
export function namesText(names: string[] | undefined): string {
  if (!names?.length) return "No item has this grade";
  const more = names.length - NAMED;
  return `${names.slice(0, NAMED).join(", ")}${more > 0 ? ` and ${more.toLocaleString("en-US")} more` : ""}`;
}

/** Items of the grade named beside its place, as in the Database window's drops. */
const NAMED = 6;
const WAIT_MS = 300;

export default function GradeBag({ tableId, grade }: { tableId: number; grade: string }) {
  const archiveId = useApp((s) => s.tables[tableId]?.archiveId ?? 0);
  const setups = useSetups();
  const databases = databasesOf(setups, archiveId);
  const db = gradesDatabase(databases, archiveId);
  const names = useGradeNames(archiveId || db?.clientId);
  const [bag, setBag] = useState<{ grade: string; text: string } | null>(null);
  const [client, index] = [db?.clientId, db?.index];
  // With no database connected, the client's own item table names the grade's items.
  useEffect(() => {
    if (db || !archiveId || !/^\d+$/.test(grade) || Number(grade) === 0) return;
    let live = true;
    bagsOf(archiveId).then((bags) => namesText(bags.get(Number(grade))), errorMessage).then((text) => live && setBag({ grade, text }));
    return () => void (live = false);
  }, [db, archiveId, grade]);
  useEffect(() => {
    if (client === undefined || index === undefined || !/^\d+$/.test(grade) || Number(grade) === 0) return;
    let live = true;
    const wait = setTimeout(() => {
      dbApi.browse(client, index, "Items", { column: "Grade", value: String(Number(grade)) }, 0, NAMED).then(bagText, errorMessage).then((text) => live && setBag({ grade, text }));
    }, WAIT_MS);
    return () => ((live = false), clearTimeout(wait));
  }, [client, index, grade]);
  if (!/^\d+$/.test(grade) || Number(grade) === 0) return null;
  return (
    <span className="flex min-w-0 flex-col gap-0.5 text-xs text-text-1">
      <GradeName mark={markOf(names, grade)} />
      {bag?.grade === grade && <span className="line-clamp-2 break-words" title={bag.text}>{bag.text}</span>}
    </span>
  );
}
