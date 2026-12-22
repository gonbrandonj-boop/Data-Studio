// The Format menu of anything the studio can write in another form: its formats, the ticked one its
// own, and the question before a format drops what it cannot hold. What is read and changed is the caller's.
import { useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { Check } from "lucide-react";
import { errorMessage } from "../lib/api";
import { useApp } from "../stores/app";
import { Modal } from "./Modal";
import { menuEntries, menuRefused, type FormatWords, type MenuEntry, type MenuItem } from "../features/table/formatWords";
import { Popover } from "../features/table/Popover";
import { FieldsFared } from "../features/table/FieldsFared";
import type { FieldFared } from "../features/table/faredWords";
import { formatPick } from "./formatPick";
import { Button } from "./ui/primitives";

const ITEM = "flex w-full items-start gap-2 rounded-sm px-2 py-1.5 text-left hover:bg-bg-3 disabled:hover:bg-transparent";

type Props<D> = {
  /** The selector of the button it hangs from. */
  button: string;
  words: FormatWords;
  /** The formats, read once when the menu opens, and a line shown below them. */
  load: () => Promise<{ items: MenuItem[]; note: string | null }>;
  /** With `accept` null, a dry run: what the format would drop and fill in, nothing changed; null when there is nothing
   *  to go on with. Else the change itself, after the menu closed: `accept` is the dry run the user said yes to. */
  change: (id: string, accept: D | null, label: string) => Promise<D | null>;
  /** Opens the caller's own dialog for a format of other files (`how: "copy"`). */
  copy?: (id: string) => void;
  onClose: () => void;
};

export default function FormatControl<D extends { lost: string[]; filled: string[]; fields?: FieldFared[] }>({ button, words, load, change, copy, onClose }: Props<D>) {
  const toast = useApp((s) => s.toast);
  const [menu, setMenu] = useState<{ items: MenuItem[]; note: string | null } | null>(null);
  const [picks] = useState(formatPick);
  const [asking, setAsking] = useState<{ id: string; label: string; dry: D } | null>(null);

  useEffect(() => picks.shown(), [picks]);
  useEffect(() => {
    let current = true;
    load().then(
      (m) => current && setMenu(m),
      (e) => current && (toast("error", errorMessage(e)), onClose()),
    );
    return () => {
      current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- read once, for the file as it is when the menu opens
  }, []);

  const apply = (id: string, label: string, dry: D) => {
    flushSync(onClose);
    change(id, dry, label).catch((e: unknown) => toast("error", errorMessage(e)));
  };

  const pick = async (e: MenuEntry) => {
    if (e.disabled || picks.picked()) return;
    if (e.copy) return copy?.(e.id);
    await picks.pick<D>({
      dryRun: () => change(e.id, null, e.text),
      ask: (dry) => setAsking({ id: e.id, label: e.text, dry }),
      apply: (dry) => apply(e.id, e.text, dry),
      close: onClose,
      fail: (err) => {
        toast("error", errorMessage(err));
        onClose();
      },
    });
  };

  if (asking) {
    return (
      <Modal
        title={`${asking.label} cannot hold everything`}
        onClose={onClose}
        footer={
          <>
            <Button tone="ghost" onClick={onClose}>
              Cancel
            </Button>
            {/* Only this yes changes anything, and it hands back the dry run its lists came from. */}
            <Button tone="primary" onClick={() => apply(asking.id, asking.label, asking.dry)}>
              Change without these values
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-2 px-4 py-3 text-sm text-text-1">
          <p>{words.ask}</p>
          <p className="font-semibold text-text-0">Not kept</p>
          <ul className="list-disc pl-4" data-selectable>
            {asking.dry.lost.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
          {asking.dry.filled.length > 0 && (
            <>
              <p className="font-semibold text-text-0">Filled in</p>
              <ul className="list-disc pl-4" data-selectable>
                {asking.dry.filled.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            </>
          )}
          <FieldsFared fields={asking.dry.fields ?? []} />
        </div>
      </Modal>
    );
  }

  const refused = menuRefused(menu?.items ?? []);
  return (
    <Popover button={button} label="Format" className="w-[340px] p-1" onClose={onClose}>
      <div role="menu" aria-label="Format" aria-busy={menu === null}>
        {menu === null && <div className="px-2 py-1.5 text-text-3">Reading the {words.thing}'s format…</div>}
        {menu?.items.length === 0 && <div className="px-2 py-1.5 text-text-3">{words.none}</div>}
        {menu &&
          menuEntries(menu.items, words).map((e) => (
            <button key={e.id} type="button" role="menuitemradio" aria-checked={e.checked} disabled={e.disabled} title={e.title} className={ITEM} onClick={() => void pick(e)}>
              <Check size={14} className={e.checked ? "mt-0.5 shrink-0 text-gold" : "invisible mt-0.5 shrink-0"} />
              <span className="flex min-w-0 flex-col">
                <span className={e.disabled && !e.checked ? "text-text-3" : "text-text-0"}>{e.text}</span>
                {e.note && <span className="text-2xs text-text-3">{e.note}</span>}
                {e.detail && <span className="text-2xs text-text-2">{e.detail}</span>}
              </span>
            </button>
          ))}
      </div>
      {refused && <p className="border-t border-line px-2 py-1.5 text-2xs text-text-3">{refused}</p>}
      {menu?.note && <p className="border-t border-line px-2 py-1.5 text-2xs text-text-3">{menu.note}</p>}
    </Popover>
  );
}
