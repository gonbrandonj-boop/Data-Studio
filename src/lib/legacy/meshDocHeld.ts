// What closing a tab would lose of the model documents it opened (mesh_doc.rs). A tab can have opened several (a
// row's model drawn from several files) and shows one at a time, and a tab that is not shown is unmounted: so what
// each document says is remembered here, whoever heard it, and not asked of a panel on screen. No import: the tabs'
// store reads it at startup.

/** What closing a tab would lose: steps of a document, or an edit typed and not made a step. Steps are said by every
 *  tab that has their document open, also while another has it: the window, the client or several tabs can close
 *  together, and then nobody else would have said it. */
export const PENDING = "model steps that are not in the client's change list";
export const SHARED = `${PENDING} (another tab shows this model too, and keeps them while it is open)`;
export const TYPED = "a model edit that is typed and not made a step";
/** What a scene's tab holds while no project file has all of it. */
export const SCENE_UNSAVED = "scene changes that are in no project file";

/** What is remembered: each document with whether it has such steps, its client and the tabs that have it open, and
 *  each tab's panels that hold a typed edit. */
export interface Kept {
  docs: Map<number, { archiveId: number; changed: boolean; holders: Set<string> }>;
  typed: Map<string, Set<string>>;
}
export const newKept = (): Kept => ({ docs: new Map(), typed: new Map() });
const own = newKept();

/** Notes what the document `doc` says now, from a command's answer or from what the backend told. `open`: whether a
 *  tab is still there: an answer that comes after its tab closed must not bring the tab's document back. Answers the
 *  tabs for which what closing would lose may have changed. */
export function noteDoc(doc: { docId: number; archiveId: number; changed: boolean; holders: string[] }, kept: Kept = own, open: (holder: string) => boolean = () => true): string[] {
  const before = kept.docs.get(doc.docId)?.holders ?? [];
  const holders = doc.holders.filter(open);
  if (holders.length) kept.docs.set(doc.docId, { archiveId: doc.archiveId, changed: doc.changed, holders: new Set(holders) });
  else kept.docs.delete(doc.docId);
  return [...new Set([...before, ...holders])];
}

/** Notes whether the panel `panel` of the tab `holder` holds an edit that is typed and not made. */
export function noteTyped(holder: string, panel: string, typed: boolean, kept: Kept = own): void {
  const panels = kept.typed.get(holder) ?? new Set<string>();
  if (typed) panels.add(panel);
  else panels.delete(panel);
  if (panels.size) kept.typed.set(holder, panels);
  else kept.typed.delete(holder);
}

/** What closing the tab `holder` would lose (null: nothing): steps before typing, steps only it holds before steps
 *  another tab holds too. */
export function pendingOf(holder: string, kept: Kept = own): string | null {
  const mine = [...kept.docs.values()].filter((d) => d.changed && d.holders.has(holder));
  if (mine.some((d) => d.holders.size === 1)) return PENDING;
  if (mine.length) return SHARED;
  return kept.typed.has(holder) ? TYPED : null;
}

/** Whether what the tab `holder` says it holds (`said`) is steps and nothing else: a closing studio can leave those on
 *  disk. An edit typed beside them is lost either way. */
export const onlySteps = (holder: string, said: string, kept: Kept = own): boolean =>
  said === SCENE_UNSAVED || ((said === PENDING || said === SHARED) && !kept.typed.has(holder));

/** The tab `holder` closed: its documents are let go and what it typed is gone. Answers whether it had a document
 *  open, and the tabs that now are the only ones on a document it shared. */
export function forgetHolder(holder: string, kept: Kept = own): { held: boolean; others: string[] } {
  let held = false;
  const others = new Set<string>();
  for (const [id, d] of kept.docs) {
    if (!d.holders.delete(holder)) continue;
    held = true;
    if (!d.holders.size) kept.docs.delete(id);
    else for (const h of d.holders) others.add(h);
  }
  kept.typed.delete(holder);
  return { held, others: [...others] };
}

/** Whether a document of the client `archiveId` is open: only then is its change list worth a look. */
export const hasDocs = (archiveId: number, kept: Kept = own): boolean => [...kept.docs.values()].some((d) => d.archiveId === archiveId);

/** Whether closing the tabs `closing` together loses nothing of what the tab `holder` says it holds: it holds only
 *  steps, and each of their documents is open in a tab that stays. Then closing it needs no question. */
export function keptByOthers(holder: string, closing: string[], kept: Kept = own): boolean {
  if (kept.typed.has(holder)) return false;
  const mine = [...kept.docs.values()].filter((d) => d.changed && d.holders.has(holder));
  return mine.length > 0 && mine.every((d) => [...d.holders].some((h) => !closing.includes(h)));
}
