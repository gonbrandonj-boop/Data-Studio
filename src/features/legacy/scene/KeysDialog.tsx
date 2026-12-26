// The model editor's keys: each action's key in force, where the user changes it (lib/modelKeys.ts).

import { useEffect, useState } from "react";
import { RotateCcw } from "lucide-react";
import { Button, IconButton } from "../../../components/ui/primitives";
import { FooterNote, Modal } from "../../../components/Modal";
import { bindingOf, changed, DEFAULT_MODEL_KEYS, fixedWhy, labelOf, MODEL_ACTIONS, putInForce, rebind, reset, scopeOf, shown, useModelKeys, type ModelAction, type Scope } from "../../../lib/modelKeys";

/** `KeyboardEvent.key` of what is only held with a key. */
const HELD = ["Control", "Shift", "Alt", "AltGraph", "Meta"];
const GROUPS: { scope: Scope; title: string }[] = [
  { scope: "both", title: "Everywhere in the model editor" },
  { scope: "mesh", title: "While points, edges and faces are edited" },
  { scope: "scene", title: "While whole objects are edited" },
];

/** Gives the next key pressed to `changing`, until it has one or Escape is pressed. */
function useNextKey(changing: ModelAction | null, onRefused: (why: string | null) => void, onDone: () => void) {
  useEffect(() => {
    if (!changing) return;
    const press = (e: KeyboardEvent) => {
      // Meanwhile no key is the window's or a button's: Escape would close it, Enter press Change again.
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape") return onDone();
      if (e.repeat || HELD.includes(e.key)) return;
      const why = putInForce(rebind(useModelKeys.getState(), changing, bindingOf(e)));
      onRefused(why);
      if (!why) onDone();
    };
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [changing]);
}

function ActionRow({ id, changing, onChange, onReset }: { id: ModelAction; changing: boolean; onChange: () => void; onReset: () => void }) {
  const keys = useModelKeys();
  const fixed = fixedWhy(id);
  return (
    <tr className="border-b border-line last:border-0">
      <th scope="row" className="w-36 py-1 pr-4 font-mono font-medium whitespace-nowrap text-text-0">{changing ? "Press a key…" : shown(keys[id])}</th>
      <td className="py-1">
        {labelOf(id)}
        {fixed && <span className="block text-text-2">Fixed. {fixed}</span>}
      </td>
      <td className="py-0.5 pl-2 whitespace-nowrap">
        {!fixed && (
          <span className="flex items-center justify-end gap-1">
            <Button aria-pressed={changing} aria-label={`Change the key of “${labelOf(id)}”`} onClick={onChange}>Change</Button>
            <IconButton icon={RotateCcw} label={`Reset “${labelOf(id)}” to ${shown(DEFAULT_MODEL_KEYS[id])}`} disabled={!changed(keys, id)} onClick={onReset} />
          </span>
        )}
      </td>
    </tr>
  );
}

export function KeysDialog({ onClose }: { onClose: () => void }) {
  const keys = useModelKeys();
  /** The action that gets the next key pressed. */
  const [changing, setChanging] = useState<ModelAction | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const stop = () => (setRefused(null), setChanging(null));
  useNextKey(changing, setRefused, stop);
  const change = (id: ModelAction) => (setRefused(null), setChanging(changing === id ? null : id));
  const back = (id?: ModelAction) => (setChanging(null), setRefused(putInForce(reset(keys, id))));

  return (
    <Modal
      title="Keys of the model editor" onClose={onClose} width={640}
      footer={
        <>
          {refused ? (
            <FooterNote alert tone="text-err">{refused}{changing ? " Press another key, or Escape to keep the old one." : ""}</FooterNote>
          ) : (
            changing && <FooterNote tone="text-text-1">Press the new key of “{labelOf(changing)}”. Escape keeps {shown(keys[changing])}.</FooterNote>
          )}
          <Button disabled={!MODEL_ACTIONS.some((id) => changed(keys, id))} onClick={() => back()} title="Every action gets the studio's own key again">Reset all</Button>
          <Button tone="ghost" onClick={onClose}>Close</Button>
        </>
      }
    >
      <p className="mb-2 text-xs text-text-1">
        Change gives an action the next key you press, with Ctrl, Shift and Alt as you hold them. A key that another action has in the same place is refused. The keys are kept on this PC.
      </p>
      {GROUPS.map(({ scope, title }) => (
        <section key={scope} aria-label={title} className="mt-4">
          <h3 className="mb-1 text-xs font-semibold text-text-0">{title}</h3>
          <table aria-label={title} className="w-full text-left text-xs text-text-1">
            <tbody>
              {MODEL_ACTIONS.filter((id) => scopeOf(id) === scope).map((id) => (
                <ActionRow key={id} id={id} changing={changing === id} onChange={() => change(id)} onReset={() => back(id)} />
              ))}
            </tbody>
          </table>
        </section>
      ))}
    </Modal>
  );
}
