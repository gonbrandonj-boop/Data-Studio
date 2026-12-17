// An old client's clip (.ANI) read as the client reads it (no signature: key offset 2; ANI_V2: key
// offset 1) and played in the model viewer's skeleton player. Episode 6's two ANI_V8 files are
// refused in words. Loaded on first use (route.ts).

import { useEffect, useState } from "react";
import { CircleAlert } from "lucide-react";
import { api, errorMessage, type ModelInfo } from "../../lib/api";
import { stageApi } from "../../lib/legacy/stageApi";
import { useApp } from "../../stores/app";
import { EmptyState } from "../../components/ui/primitives";
import { Viewer } from "../ModelViewer";
import { WithFormat } from "./FileFormat";

export default function LegacyClip({ tabKey, archiveId, entry }: { tabKey: string; archiveId: number; entry: number }) {
  const [info, setInfo] = useState<ModelInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const setAssetDoc = useApp((s) => s.setAssetDoc);

  useEffect(() => {
    let cancelled = false;
    stageApi
      .clip(archiveId, entry)
      .then((i) => {
        if (cancelled) return void api.modelClose(i.modelId).catch(() => undefined);
        const old = useApp.getState().assetDocs[tabKey];
        if (old !== undefined && old !== i.modelId) void api.modelClose(old).catch(() => undefined);
        setInfo(i);
        setError(null);
        setAssetDoc(tabKey, i.modelId);
      })
      .catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [archiveId, entry, tabKey, setAssetDoc]);

  if (error)
    return (
      <EmptyState icon={CircleAlert} title="The client does not read this file">
        {error}
      </EmptyState>
    );
  if (!info) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  return (
    <WithFormat archiveId={archiveId} entry={entry} name={info.title}>
      <Viewer key={info.modelId} info={info} />
    </WithFormat>
  );
}
