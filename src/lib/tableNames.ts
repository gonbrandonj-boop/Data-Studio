// The names of a server map's lists, and of file tabs.

/** The lists of a server map (the app's tables/server_map.rs), and its root. */
const MAP_LISTS = new Map(Object.entries({
  ServerMap: "Server map",
  monster_areas: "Monster areas",
  npcs: "NPCs",
  portals: "Portals",
  respawn_areas: "Respawn areas",
  ladders: "Ladders",
  named_areas: "Named areas",
  objects: "Other objects",
  monsters: "Monsters",
  points: "Points",
  boxes: "Boxes",
}));

/** One of the game's maps (vGAM), its walls for players (vWAL), or a map file elsewhere (vMAP). */
export const isServerMap = (schemaId: string): boolean => ["vGAM", "vWAL", "vMAP"].includes(schemaId);

/** A character file: the body parts, items, actions or models a client's .MLT, .ITM, .ALT or .MON lists. */
export const isCharacterFile = (schemaId: string): boolean => ["MLT_", "ITM_", "ALT_", "MON_"].includes(schemaId);

/** The name of a table's list on the screen. */
export const listTitle = (schemaId: string, list: string): string => (isServerMap(schemaId) && MAP_LISTS.get(list)) || list;

/** The tab of a file on the disk: with its folder behind the name while one of the `open` tabs has that name. */
export function fileTabTitle(name: string, path: string, open: string[]): string {
  return open.some((t) => t.toLowerCase() === name.toLowerCase()) ? `${name} (${path.split(/[\\/]/).at(-2)})` : name;
}
