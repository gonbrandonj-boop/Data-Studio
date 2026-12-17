// A library recipe's words in the Keys dialog: its roles, its layers, and whether it holds a script. Pure, for the
// dialog and its tests; a recipe that did not read is never passed here.
import type { SahRecipeDoc, SahRecipeEntry, SahRecipeFacts } from "../../lib/api.ts";

/** Its roles' names; `key` when it names none. */
export const roleNames = (doc: SahRecipeDoc) => (doc.roles?.length ? doc.roles.map((r) => r.name) : ["key"]);
/** Its layers' kinds in order, `?` for one that is not a layer; nothing when it has no list of layers. */
export const layerWords = (doc: SahRecipeDoc) =>
  (Array.isArray(doc?.layers) ? doc.layers : []).map((l) => (l && typeof l === "object" && "kind" in l ? String((l as { kind: unknown }).kind) : "?")).join(" → ");

/** Whether any of `layers`, nested ones too, is a script. */
export const hasScript = (layers: unknown): boolean =>
  Array.isArray(layers) &&
  layers.some((l) => l && typeof l === "object" && ((l as { kind?: unknown }).kind === "script" || hasScript((l as { layers?: unknown }).layers)));

/** The key roles its scripts will see, from the engine's `scriptRoles`: `key (layer 2)`, or `no keys`. */
export const scriptRolesWords = (facts: SahRecipeFacts | undefined) => {
  const seen = (facts?.scriptRoles ?? []).filter(([, roles]) => roles.length > 0);
  return seen.length ? seen.map(([at, roles]) => `${roles.join(", ")} (layer ${at})`).join("; ") : "no keys";
};

/** Whether its "Allow key writes" switch is shown: only for a recipe the engine says combines a key with the data. */
export const showsKeyWrites = (entry: SahRecipeEntry) => !entry.unread && entry.facts?.exposesKeys === true;

/** The engine's notes on it, shown as plain warnings; none for a recipe that did not read. */
export const recipeNotes = (entry: SahRecipeEntry) => (entry.unread ? [] : (entry.facts?.notes ?? []));
