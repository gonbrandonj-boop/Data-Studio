// Which of the files a client's map names the client does not have: every model, music and sound name of the map's
// lists and its effect file, asked of the client once (mapsApi.files, the entries its own reader finds) and again when
// the map names another file. The list of placed things marks the rows of a missing file, and a place's card says it.
// Only a read: nothing is taken out of the map for a file that is not there.

import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "../../lib/api";
import { mapsApi } from "../../lib/legacy/mapsApi";
import type { WorldDoc } from "../world/mapModel";
import { pathsOf } from "./atmosphere/atmosphere";
import { filesNamed, fileWord } from "./inspect";

const NONE: ReadonlySet<string> = new Set();

export interface MissingFiles {
  /** The files not in the client, as `fileWord`s; empty while they are asked. */
  missing: ReadonlySet<string>;
  /** The client was asked: a file not in `missing` is in it. */
  known: boolean;
  /** Why the client could not be asked. */
  problem: string | null;
}

export function useMissingFiles(archiveId: number | null, doc: WorldDoc | null): MissingFiles {
  const files = useMemo(() => (doc ? filesNamed(doc, pathsOf) : []), [doc]);
  // The same names are asked once, however often the map's rows change.
  const asked = useMemo(() => files.map((f) => `${f.layer}|${f.paths.join("|")}`).join("\n"), [files]);
  const [got, setGot] = useState<{ of: string; missing: ReadonlySet<string>; problem: string | null } | null>(null);
  const of = `${archiveId}\n${asked}`;
  useEffect(() => {
    if (archiveId === null || !doc) return;
    // A map that names no file has none missing, and nothing to ask.
    if (!files.length) return void setGot({ of, missing: NONE, problem: null });
    let live = true; // the latest answer wins
    const paths = files.flatMap((f) => f.paths);
    mapsApi.files(archiveId, paths).then(
      (entries) => {
        if (!live) return;
        const missing = new Set<string>();
        let at = 0;
        for (const f of files) {
          // A path past what the client answers for at once is not said to be missing.
          const found = f.paths.some((_, i) => at + i >= entries.length || entries[at + i] !== null);
          at += f.paths.length;
          if (!found) missing.add(fileWord(f.layer, f.name));
        }
        setGot({ of, missing, problem: null });
      },
      (e: unknown) => live && setGot({ of, missing: NONE, problem: errorMessage(e) }),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [of]);
  return useMemo(() => (got?.of === of ? { missing: got.missing, known: got.problem === null, problem: got.problem } : { missing: NONE, known: false, problem: null }), [got, of]);
}
