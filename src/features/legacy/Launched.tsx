// The file the studio was started with (a double click on a .sah or .patch, once the user
// turned that on in Settings) opens once: a client archive as its client, a patch read only, as "Open a patch" shows it.
import { Suspense, useEffect, useState } from "react";
import { errorMessage } from "../../lib/api";
import { associateApi } from "../../lib/legacy/associateApi";
import { useApp } from "../../stores/app";
import { openClient } from "./actions";
import { ApplyPatches } from "./route";

export function Launched() {
  const [patch, setPatch] = useState<string | null>(null);
  useEffect(() => {
    associateApi.launched().then(
      (path) => {
        if (path && /\.patch$/i.test(path)) setPatch(path);
        else if (path) void openClient(path);
      },
      (e: unknown) => useApp.getState().toast("error", `The file the studio was started with did not open: ${errorMessage(e)}`, "message"),
    );
  }, []);
  if (!patch) return null;
  return (
    <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
      <ApplyPatches archiveId={null} apply={false} path={patch} onClose={() => setPatch(null)} />
    </Suspense>
  );
}
