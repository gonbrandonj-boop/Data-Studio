import { invoke } from "@tauri-apps/api/core";

/** Where the server map open as `tableId` finds its ground: `linked`, it lies in an old server's Data folder linked to a
 *  client, and stands on that client's ground (`client`, null while that client is not open). */
export const groundClient = (tableId: number) => invoke<{ linked: boolean; client: number | null }>("legacy_map_client", { tableId });
