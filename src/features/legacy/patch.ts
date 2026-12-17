// The patch dialogs' rules: a patch's name, why Make is off, the patches to apply in number order and
// why Apply is off, in words. Pure: no React, no Tauri.
import type { PatchPlan, PatchView } from "../../lib/legacy/patchApi.ts";
import type { RootAction } from "./setup.ts";

/** Where Make patch takes the files from. */
export type PatchSource = "client" | "patch" | "folder";

export const SOURCES: { source: PatchSource; label: string; hint: string }[] = [
  { source: "client", label: "The changes saved since the last patch", hint: "What the client’s saves changed since the last patch made here (before any, since its first save)." },
  { source: "patch", label: "An earlier patch, with those changes", hint: "Every file of the earlier patch, the changes saved since the last patch over them." },
  { source: "folder", label: "Every file of a folder", hint: "Each file below the folder, by its path below it, as a client built from it would hold it." },
];

/** The highest number `ps` and four digits name. */
const MAX_NUMBER = 9999;

/** `ps0056.patch`: the name EP4's updater asks for. */
export function patchName(number: number): string {
  return `ps${String(number).padStart(4, "0")}.patch`;
}

/** A number typed into the dialog, or null when it is no whole number from 1 to 9999. */
export function numberFrom(text: string): number | null {
  if (!/^\d{1,4}$/.test(text.trim())) return null;
  const n = Number(text.trim());
  return n >= 1 && n <= MAX_NUMBER ? n : null;
}

/** Why Make cannot run yet, or null. */
export function makeWhy(source: PatchSource, plan: PatchPlan | null, earlier: PatchView | null, folder: string | null, into: string | null, number: number | null): string | null {
  // Both client sources make the patch of the index the plan was read from.
  if (source !== "folder" && !plan) return "The client’s saved changes are being read";
  if (source === "client" && plan) {
    if (plan.since === null) return "Nothing to count the changes from: make the patch from a folder of the changed files";
    if (plan.count === 0) return "Nothing changed since the last patch";
  }
  if (source === "patch" && !earlier) return "Open the earlier patch first";
  if (source === "folder" && !folder) return "Choose the folder to make the patch from first";
  if (number === null) return `Type the patch’s number, 1 to ${MAX_NUMBER}`;
  if (!into) return "Choose the folder for the patch first";
  return null;
}

/** The patches chosen, in the order they are applied: by number, those with none last. */
export function inNumberOrder(views: PatchView[]): PatchView[] {
  return [...views].sort((a, b) => (a.number ?? Infinity) - (b.number ?? Infinity) || a.name.localeCompare(b.name));
}

/** Why Apply cannot run, or null: a patch is applied by its number, so each needs one, and no two the same. */
export function applyWhy(views: PatchView[]): string | null {
  if (views.length === 0) return "Choose the patches to apply first";
  const unnamed = views.find((v) => v.number === null);
  if (unnamed) return `${unnamed.name} is not named ps and a number, so its place among patches is not known`;
  const seen = new Set<number>();
  for (const v of views) {
    if (seen.has(v.number!)) return `Two patches are number ${v.number}: apply one of them`;
    seen.add(v.number!);
  }
  return null;
}

/** "3 replace files the client has, 2 are new". */
export function replacesText(view: PatchView): string {
  const replaced = view.files.filter((f) => f.replaces).length;
  return `${replaced} replace files the client has, ${view.files.length - replaced} are new`;
}

/** The patch dialog a Client root menu item opens, or null for another item. */
export type PatchDialog = "make" | "open" | "apply";
export function patchDialog(action: RootAction): PatchDialog | null {
  return action === "patch" ? "make" : action === "openPatch" ? "open" : action === "applyPatches" ? "apply" : null;
}
