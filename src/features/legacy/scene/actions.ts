// Opening a scene in a tab of its own: a new one with nothing in it, a source project from the disk, or the unsaved
// steps a studio left. A scene needs no client and no project of the studio.

import { api, errorMessage } from "../../../lib/api";
import { held } from "../../../lib/held";
import { SCENE_UNSAVED } from "../../../lib/legacy/meshDocHeld";
import { typedHeld } from "./sceneRules";
import { sceneApi, type SceneView } from "../../../lib/legacy/sceneApi";
import { useApp } from "../../../stores/app";
import { noteSteps } from "../closeAssets";

export const sceneKey = (docId: number) => `scene:${docId}`;

/** What the tab says it holds that a closing would lose: what was typed and not made (which no file of kept steps
 *  has), else steps that are in no project file (which stay on disk), else nothing. */
export function noteTyped(key: string, changed: boolean, typed: string | null): void {
  if (!useApp.getState().tabs.some((t) => t.key === key)) return;
  useApp.getState().setPending(key, typed ? `typed and not made a step: ${typed}` : changed ? SCENE_UNSAVED : null);
}

/** Notes what the scene holds now, whether or not its tab is on screen: the tab is named after it and counted as
 *  unsaved work, and the window asks before it closes. A tab that is gone says nothing. */
export function noteScene(view: SceneView): void {
  const key = sceneKey(view.docId);
  noteSteps(key, view.changed);
  const tab = useApp.getState().tabs.find((t) => t.key === key);
  if (!tab) return;
  // Its name, and where its save goes: the bottom bar says the second before anything is saved (statusRules.ts `sceneTarget`).
  if (tab.title !== view.title || (tab.scene?.file ?? null) !== view.file)
    useApp.setState((s) => ({ tabs: s.tabs.map((t) => (t.key === key ? { ...t, title: view.title, scene: { docId: view.docId, file: view.file } } : t)) }));
  noteTyped(key, view.changed, typedHeld(held, key, view.objects));
}

/** Brings the scene's tab to the front, opening one when it has none. */
export function showScene(view: SceneView): void {
  const key = sceneKey(view.docId);
  useApp.setState((s) => ({
    tabs: s.tabs.some((t) => t.key === key) ? s.tabs : [...s.tabs, { key, kind: "scene", title: view.title, scene: { docId: view.docId, file: view.file } }],
    activeTab: key,
  }));
}

const failed = (e: unknown) => void useApp.getState().toast("error", errorMessage(e), "message");

/** A new scene with nothing in it. */
export async function newScene(): Promise<void> {
  await sceneApi.new().then(showScene, failed);
}

/** Opens a source project (.shmodel) from the disk, or the one asked for. One that is open is brought to the front. */
export async function openScene(path?: string): Promise<void> {
  try {
    const file = path ?? (await api.pickFile("Open a model project", ["shmodel"], "Model project"));
    if (file) showScene(await sceneApi.open(file));
  } catch (e) {
    failed(e);
  }
}

/** Opens the unsaved steps a studio left as a scene. */
export async function openKeptScene(file: string): Promise<void> {
  await sceneApi.keptOpen(file).then(showScene, failed);
}
