// Help's "Keys of the 3D map": each command's key in force, where the user changes it (lib/keyBindings.ts), and under
// them what stays as it is (mapKeys.ts and the studio's own keys).

import { useEffect, useState } from "react";
import { RotateCcw } from "lucide-react";
import { Button, IconButton } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { changed, COMMAND_IDS, DEFAULT_KEYS, keyText, nameOf, rebind, reset, RESERVED, useMapKeys, type CommandId } from "../../lib/keyBindings";
import { FIXED_KEYS } from "./mapKeys";

/** `KeyboardEvent.key` of what is only held with a key. */
const HELD = ["Control", "Shift", "Alt", "AltGraph", "Meta"];
const KEY = "py-1 pr-4 font-mono font-medium whitespace-nowrap text-text-0";

export function MapKeysDialog({ onClose }: { onClose: () => void }) {
  const keys = useMapKeys();
  /** The command that gets the next key pressed. */
  const [changing, setChanging] = useState<CommandId | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!changing) return;
    const press = (e: KeyboardEvent) => {
      // Meanwhile no key is the window's or a button's: Escape would close it, Enter press Change again.
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setChanging(null);
      if (e.repeat || HELD.includes(e.key)) return;
      const why = rebind(changing, { code: e.code, ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey, alt: e.altKey });
      setRefused(why);
      if (!why) setChanging(null);
    };
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [changing]);
  const change = (id: CommandId | null) => (setRefused(null), setChanging(id));
  const back = (id?: CommandId) => (setChanging(null), setRefused(reset(id)));

  return (
    <Modal
      title="Keys of the 3D map" onClose={onClose} width={640}
      footer={
        <>
          {refused ? (
            <FooterNote alert tone="text-err">{refused}{changing ? " Press another key, or Escape to keep the old one." : ""}</FooterNote>
          ) : (
            changing && <FooterNote tone="text-text-1">Press the new key of “{nameOf(changing)}”. Escape keeps {keyText(keys[changing])}.</FooterNote>
          )}
          <Button disabled={!COMMAND_IDS.some((id) => changed(keys, id))} onClick={() => back()} title="Every command gets the studio's own key again">Reset all</Button>
          <Button tone="ghost" onClick={onClose}>Close</Button>
        </>
      }
    >
      <p className="mb-2 text-xs text-text-1">
        Change gives a command the next key you press, with Ctrl, Shift and Alt as you hold them. A key that another command has is refused. The keys are kept on this PC.
      </p>
      <table className="w-full text-left text-xs text-text-1">
        <tbody>
          {COMMAND_IDS.map((id) => (
            <tr key={id} className="border-b border-line">
              <th scope="row" className={KEY}>{changing === id ? "Press a key…" : keyText(keys[id])}</th>
              <td className="py-1">{nameOf(id)}</td>
              <td className="py-0.5 pl-2 whitespace-nowrap">
                <span className="flex items-center justify-end gap-1">
                  <Button aria-pressed={changing === id} aria-label={`Change the key of “${nameOf(id)}”`} onClick={() => change(changing === id ? null : id)}>Change</Button>
                  <IconButton icon={RotateCcw} label={`Back to ${keyText(DEFAULT_KEYS[id])}`} disabled={!changed(keys, id)} onClick={() => back(id)} />
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="mt-4 mb-1 text-xs text-text-1">These stay as they are. No command can have Escape, Enter or Tab, nor a key of the studio:</p>
      <table className="w-full text-left text-xs text-text-1">
        <tbody>
          {[...FIXED_KEYS, ...RESERVED.map(([key, does]) => [keyText(key), does] as const)].map(([key, does]) => (
            <tr key={key} className="border-b border-line last:border-0">
              <th scope="row" className={KEY}>{key}</th>
              <td className="py-1">{does}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Modal>
  );
}
