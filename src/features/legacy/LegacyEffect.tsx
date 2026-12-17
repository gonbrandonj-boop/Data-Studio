// An old client's effect: an .EFT (EFT, EF2 or EF3), .3DE or .Seff read as the client reads it, in
// the effect inspector (ModelViewer's Viewer), with its textures and meshes found in its own
// client. Loaded on first use (route.ts).

import { useEffect, useState } from "react";
import { CircleAlert } from "lucide-react";
import { api, errorMessage, type ModelInfo } from "../../lib/api";
import { modelsApi } from "../../lib/legacy/modelsApi";
import { useApp } from "../../stores/app";
import { EmptyState } from "../../components/ui/primitives";
import { Viewer } from "../ModelViewer";
import { WithFormat } from "./FileFormat";

export default function LegacyEffect({ tabKey, archiveId, entry }: { tabKey: string; archiveId: number; entry: number }) {
  const [info, setInfo] = useState<ModelInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const setAssetDoc = useApp((s) => s.setAssetDoc);

  useEffect(() => {
    let cancelled = false;
    modelsApi
      .effect(archiveId, entry)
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
      // The studio's own refusals (its zero-fill budget) are not the client's.
      <EmptyState icon={CircleAlert} title={/the studio /.test(error) ? "The studio does not read this file" : "The client does not read this file"}>
        {error}
      </EmptyState>
    );
  if (!info) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  return (
    <WithFormat archiveId={archiveId} entry={entry} name={info.title}>
      <Viewer key={info.modelId} info={info} tabKey={tabKey} />
    </WithFormat>
  );
}
