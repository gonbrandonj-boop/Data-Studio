// Reads and saves the user's own name, color, note and tier of the drop grades (src-tauri/src/grade_names.rs), for the
// windows that show grades. Their words are in gradeBags.ts.
import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { errorMessage } from "../../lib/api";
import { inTurn } from "../../lib/legacy/mapEditApi";
import { useApp, written } from "../../stores/app";
import type { GradeMark, GradeNames } from "./gradeBags";

const NONE: GradeNames = { grades: {}, readOnly: null };

const useNames = create<Record<string, GradeNames>>(() => ({}));
// Another project has names of its own.
useApp.subscribe((now, was) => now.project?.dir !== was.project?.dir && useNames.setState({}, true));

/** One call after the other: an older answer never comes in over a newer one. */
const TURN = "grade names";

/** The names for the tables of `archiveId`, read again with each window that shows them. */
export function useGradeNames(archiveId: number | undefined): GradeNames {
  const dir = useApp((s) => s.project?.dir);
  useEffect(() => {
    if (archiveId === undefined) return;
    const keep = (names: GradeNames) => useNames.setState({ [archiveId]: names });
    inTurn(TURN, () => invoke<GradeNames>("grade_names", { archiveId })).then(keep, (e: unknown) => keep({ ...NONE, readOnly: errorMessage(e) }));
  }, [archiveId, dir]);
  return useNames((s) => (archiveId === undefined ? undefined : s[archiveId])) ?? NONE;
}

/** Saves the `changed` fields of a grade; the others stay as the file has them. The studio closes after it (`written`). */
export const saveMark = (archiveId: number, grade: number, changed: Partial<GradeMark>): Promise<void> =>
  written(() => inTurn(TURN, () => invoke<GradeNames>("grade_names_put", { archiveId, grade, changed }))).then((names) => void (names && useNames.setState({ [archiveId]: names })));
