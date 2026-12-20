// An asset editor tab: the editor for its type. Every editor loads on first use, so none weighs on startup.

import { Suspense, lazy } from "react";
import type { AssetType } from "../lib/api";
import type { ClientPart, ClientRow, ClientTarget } from "../lib/legacy/stageApi";
import { useApp } from "../stores/app";
import { LegacyClip, LegacyEffect, LegacyMap, LegacyModel } from "./legacy/route";
import { isLegacyClip, isLegacyEffect, isLegacyMlx, readerOfName } from "./legacy/meshNames";

const TextureEditor = lazy(() => import("./TextureEditor").then((m) => ({ default: m.TextureEditor })));
const AudioEditor = lazy(() => import("./AudioEditor").then((m) => ({ default: m.AudioEditor })));
const ModelViewer = lazy(() => import("./ModelViewer").then((m) => ({ default: m.ModelViewer })));

export function Loading() {
  return <div className="p-6 text-sm text-text-2">Loading…</div>;
}

export function AssetTab({ tabKey, type, archiveId, entry, alpha, look, parts, client }: { tabKey: string; type: AssetType; archiveId: number; entry: number; alpha?: number; look?: ClientTarget["look"]; parts?: ClientPart[]; client?: ClientRow }) {
  const title = useApp((s) => s.tabs.find((t) => t.key === tabKey)?.title ?? "");
  // A mesh (.3dc .3do .smod .vani .dg) or a set list (.mlx) has its own viewer; a table row's parts are drawn below.
  if (!parts && ((type === "model" && readerOfName(title) !== null) || isLegacyMlx(title)))
    return (
      <Suspense fallback={<Loading />}>
        <LegacyModel tabKey={tabKey} archiveId={archiveId} entry={entry} />
      </Suspense>
    );
  if (type === "model" && !parts && isLegacyClip(title))
    return (
      <Suspense fallback={<Loading />}>
        <LegacyClip tabKey={tabKey} archiveId={archiveId} entry={entry} />
      </Suspense>
    );
  if (type === "effect" && isLegacyEffect(title))
    return (
      <Suspense fallback={<Loading />}>
        <LegacyEffect tabKey={tabKey} archiveId={archiveId} entry={entry} />
      </Suspense>
    );
  // A world file by its name, or a map known by its signature under another name (openFile).
  if (type === "world")
    return (
      <Suspense fallback={<Loading />}>
        <LegacyMap tabKey={tabKey} archiveId={archiveId} entry={entry} />
      </Suspense>
    );
  switch (type) {
    case "texture":
      return (
        <Suspense fallback={<Loading />}>
          <TextureEditor tabKey={tabKey} archiveId={archiveId} entry={entry} />
        </Suspense>
      );
    case "sound":
      return (
        <Suspense fallback={<Loading />}>
          <AudioEditor tabKey={tabKey} archiveId={archiveId} entry={entry} />
        </Suspense>
      );
    case "model":
      return (
        parts && (
          <Suspense fallback={<Loading />}>
            <ModelViewer tabKey={tabKey} archiveId={archiveId} alpha={alpha} look={look} parts={parts} client={client} />
          </Suspense>
        )
      );
    case "effect":
      return null;
  }
}
