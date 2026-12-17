// Which old client tables pair with the old server's database. Its own file so the table editor, loaded at startup,
// does not pull dbPairs.ts in with it (startup chunk).

/** The client tables with a table in the old server's database (`server_link.rs` `Link::of`): items, the item mall,
 *  monsters, skills. */
export const PAIRED: Record<string, string> = { ITEM: "Items", CASH: "ProductList", MONS: "Mobs", SKIL: "Skills" };
