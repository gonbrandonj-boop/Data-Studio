// The switch that lets a double click on a .sah or .patch open it in the studio, off until the
// user turns it on. Home opens it in a small dialog without a project; Settings shows it too.
import { useEffect, useState } from "react";
import { errorMessage } from "../../lib/api";
import { associateApi } from "../../lib/legacy/associateApi";
import { Switch } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";

/** The switch, as Windows has it now, and what Windows does after a change. */
export function OpenFromWindows() {
  const [on, setOn] = useState<boolean | null>(null);
  const [words, setWords] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    associateApi.get().then(
      (r) => live && (setOn(r.on), setWords(r.words)),
      (e: unknown) => live && setWords([errorMessage(e)]),
    );
    return () => void (live = false);
  }, []);
  const change = async (next: boolean) => {
    setBusy(true);
    try {
      const r = await associateApi.set(next);
      setOn(r.on);
      setWords(r.words);
    } catch (e) {
      // Refused part way, Windows may hold some of it: the switch shows what is there now.
      const now = await associateApi.get().catch(() => null);
      if (now) setOn(now.on);
      setWords([`The change was refused: ${errorMessage(e)}`]);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Switch on={on === true} onChange={(v) => void change(v)} disabled={on === null || busy}>
        Open .sah and .patch files in the studio
      </Switch>
      <p className="mt-2 text-2xs text-text-3">
        A double click on a client’s data.sah opens the client, on a .patch shows the patch. For this Windows user only.
        Another program that opens these files is left as it is; turning this off removes only the studio’s own entries.
        Windows may only pick up the change after you sign out and back in, or after a restart.
      </p>
      {words.map((w) => (
        <p key={w} className="mt-2 text-2xs text-text-1" data-selectable>
          {w}
        </p>
      ))}
    </>
  );
}

export default function OpenFromWindowsDialog({ onClose }: { onClose: () => void }) {
  return (
    <Modal title="Open from Windows" width={560} onClose={onClose}>
      <OpenFromWindows />
    </Modal>
  );
}
