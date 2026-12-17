// Which tabs "Close others" closes. Pure: no React, no store.
type TabOf = { key: string; kind: string; archiveId?: number };

/** All but Home, `keep` itself and the client or archive it is in: closing that closes every tab in it. */
export function othersOf(tabs: TabOf[], keep: string): string[] {
  const kept = tabs.find((t) => t.key === keep);
  return tabs.filter((t) => t.key !== keep && t.key !== "dashboard" && !(t.kind === "archive" && kept?.archiveId === t.archiveId)).map((t) => t.key);
}
