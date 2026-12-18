// What a settings tab holds that is not saved yet. A tab that is not in front is unmounted, so the store keeps it
// (`drafts` in stores/app.ts).
/** The `pending` key of a map tab's portal choices not made to agree yet (world/drafts.ts). */
export const choicesKey = (tableId: number): string => `portals:${tableId}`;
/** Whether a `pending` key is a map tab's portal choices ([`choicesKey`]). */
export const isChoices = (key: string): boolean => key.startsWith("portals:");

/** The closing tables' portal choices: closing asks first, as it does for other unsaved work. */
export const heldChoices = (tableIds: number[], pending: Record<string, string>): string[] => tableIds.map(choicesKey).filter((k) => !!pending[k]);

/** The `pending` and `drafts` key of a server map tab's client half: the edits of the client's world\<n>.wld made in that
 *  tab, kept there until its Save stages them (servermap/clientHalf.ts). */
export const clientKey = (tableId: number): string => `map-client:${tableId}`;

/** A key made by [`clientKey`]: the .wld page shown inside its server map's tab. */
export const isClientHalf = (key: string): boolean => key.startsWith("map-client:");

/** The closing tables whose client half holds edits ([`clientKey`]). */
export const heldHalves = (tableIds: number[], pending: Record<string, string>): string[] => tableIds.map(clientKey).filter((k) => !!pending[k]);
