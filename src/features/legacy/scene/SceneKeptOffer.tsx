// On Home: the scenes a studio left with changes that are in no project file, each opened again or discarded. A
// studio that stopped, one that was closed with the changes kept, and steps set aside are told apart in words.

import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../../../lib/api";
import { sceneApi, type SceneKept } from "../../../lib/legacy/sceneApi";
import { useApp } from "../../../stores/app";
import { Button } from "../../../components/ui/primitives";
import { openKeptScene } from "./actions";
import { keptSceneLine } from "./sceneRules";

export function SceneKeptOffer() {
  const [kept, setKept] = useState<SceneKept[]>([]);
  // Why the list could not be read. That is not "nothing was left": it is said, so that nobody takes it for that.
  const [unread, setUnread] = useState<string | null>(null);
  const tabs = useApp((s) => s.tabs.length);
  const look = useCallback(() => void sceneApi.kept().then((k) => (setKept(k), setUnread(null)), (e) => (setKept([]), setUnread(errorMessage(e)))), []);
  // Looked at when Home is shown and whenever a tab opens or closes: a scene opened from here is no longer offered.
  useEffect(look, [look, tabs]);
  if (unread)
    return (
      <div aria-label="Unsaved scenes" data-scene-kept data-unread>
        <h2 className="text-xs font-semibold text-text-0">Unsaved 3D scenes</h2>
        <p role="alert" className="mt-1 flex items-center gap-3 rounded-sm border border-line-strong bg-bg-1 px-3 py-2 text-xs text-warn">
          <span className="min-w-0 flex-1">{unread}</span>
          <Button type="button" tone="ghost" onClick={look}>Look again</Button>
        </p>
      </div>
    );
  if (!kept.length) return null;
  const discard = (k: SceneKept) =>
    useApp.getState().askConfirm({
      title: "Discard these unsaved changes?",
      text: `${keptSceneLine(k)} Discarding removes them for good. ${k.project ? "The project file stays as it was last saved." : "This scene is in no project file: nothing of it is left."}`,
      yes: "Discard",
      onYes: () => void sceneApi.keptDiscard(k.file).then(look, (e) => (useApp.getState().toast("error", errorMessage(e), "message"), look())),
    });
  return (
    <div aria-label="Unsaved scenes" data-scene-kept>
      <h2 className="text-xs font-semibold text-text-0">Unsaved 3D scenes</h2>
      <ul className="mt-1 flex flex-col gap-1.5">
        {kept.map((k) => (
          <li key={k.file} data-kept={k.how} className="flex items-center gap-3 rounded-sm border border-line-strong bg-bg-1 px-3 py-2 text-xs">
            <span className="min-w-0 flex-1 text-text-1">{keptSceneLine(k)}</span>
            <Button type="button" tone="ghost" onClick={() => discard(k)}>Discard</Button>
            <Button type="button" tone="primary" disabled={!!k.why} title={k.why ?? "Opens the scene as it was, with every step. Its project file is not written until you save."} onClick={() => void openKeptScene(k.file).then(look)}>Open</Button>
          </li>
        ))}
      </ul>
    </div>
  );
}
