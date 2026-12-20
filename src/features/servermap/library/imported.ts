// The models imported while the studio runs, by client and kind. An imported model is in the client's change list,
// which the client's folders may not show yet: it is listed with the kind's files all the same, and placed by its
// name. Kept until the studio closes; after that the change list, or the client it was applied to, has the file.

const importedOf = new Map<string, string[]>();
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** Notes `name` as imported for the kind `kindId` of client `archiveId`; once, whatever the case of its letters. */
export function noteImported(archiveId: number, kindId: string, name: string): void {
  const key = `${archiveId}:${kindId}`, had = importedOf.get(key) ?? [];
  if (!had.some((n) => same(n, name))) importedOf.set(key, [...had, name]);
}

/** The names imported for the kind that `files` does not list, in the order they were imported. */
export function importedBeside(archiveId: number, kindId: string, files: readonly { name: string }[]): string[] {
  const listed = new Set(files.map((f) => f.name.toLowerCase()));
  return (importedOf.get(`${archiveId}:${kindId}`) ?? []).filter((n) => !listed.has(n.toLowerCase()));
}
