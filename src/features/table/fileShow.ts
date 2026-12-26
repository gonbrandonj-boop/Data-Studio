// "Show in Files" (Direction D v31: the file's name in a record's head is a button into the files): where a table's
// own file is in its client, as the Files page finds a folder. Pure: no React, no store.

/** What the head calls the file: its name without its folders. */
export const fileNameOf = (title: string): string => title.split(/[\\/]/).pop() || title;

/** The folders a table's file is in, from the client's top folder down, as its title names them ("Item\Item.SData":
 *  ["Item"]). */
export const foldersOf = (title: string): string[] => title.split(/[\\/]/).slice(0, -1).filter((n) => n !== "");

/** Why a table's file cannot be shown in a client's Files; null when it can. `archiveId` 0: a file opened from the
 *  disk, of no client. `tabbed`: its client still has its own tab. */
export function showWhy(archiveId: number, tabbed: boolean): string | null {
  if (archiveId === 0) return "This table is a file of its own on your disk, not a file of a client: there is no Files page to show it in";
  return tabbed ? null : "Its client's own tab is closed: open the client again to see its files";
}

/** Ctrl+Alt+R, once a press, by the key's place too. The caller leaves AltGr out, which is Ctrl+Alt on Windows. */
export const isFileShowKey = (e: { ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean; isComposing: boolean; repeat: boolean; key: string; code: string }): boolean =>
  e.ctrlKey && e.altKey && !e.shiftKey && !e.metaKey && !e.isComposing && !e.repeat && (e.code === "KeyR" || (!/^Key[A-Z]$/.test(e.code) && e.key.toLowerCase() === "r"));
