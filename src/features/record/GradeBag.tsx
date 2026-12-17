// What a drop place's grade is: the user's own name and color for it, and, with the old server's database
// connected, the items that have it. Loads in its own chunk.
import { useEffect, useState } from "react";
import { errorMessage } from "../../lib/api";
import { dbApi } from "../../lib/legacy/dbApi";
import { databasesOf } from "../../lib/legacy/monsterExApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { bagText, gradesDatabase } from "../legacy/dropRules";
import { markOf } from "../table/gradeBags";
import { useGradeNames } from "../table/gradeMarks";
import { GradeName } from "../table/GradeName";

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
      {db && bag?.grade === grade && <span className="line-clamp-2 break-words" title={bag.text}>{bag.text}</span>}
    </span>
  );
}
