// "Add the enchant material's name": one item's description, in the record editor's draft, by the text rule of the batch
// edit's dialog (session/name_text.rs). Apply writes it with the rest.

import { useRef, useState } from "react";
import { errorMessage, type Step } from "../../lib/api";
import { nameApi, pattern } from "../table/namePattern.ts";
import { readField, type Field } from "./form.ts";
import { idOf, type Form } from "./FormFields";

export function AddMaterial({ form, f, from }: { form: Form; f: Field; from: Step[] }) {
  // What was said, and of which text: it goes when the text is another one, or written.
  const [said, setSaid] = useState<{ row: number; text: string; words: string; added: boolean } | null>(null);
  const now = useRef(form);
  now.current = form;
  const textOf = (at: Form) => at.typed.get(idOf(f))?.text ?? readField(f, at.get) ?? "";
  const material = form.get(from) ?? "";
  if (!/^[1-9]\d*$/.test(material)) return null;
  const add = async () => {
    const { tableId, row } = form, old = textOf(form);
    const same = () => now.current.row === row && now.current.get(from) === material && textOf(now.current) === old;
    try {
      const text = await nameApi.draft(tableId, ["items"], Number(material), old, pattern.last);
      if (!same()) return; // another item, material or text by now
      now.current.type(f, text);
      setSaid({ row, text, words: "Added. Apply writes it.", added: true });
    } catch (e) {
      if (same()) setSaid({ row, text: old, words: errorMessage(e), added: false });
    }
  };
  const shown = said?.row === form.row && said.text === textOf(form) && (!said.added || form.changed(f));
  return (
    <div className="flex flex-wrap items-center gap-x-2 text-xs">
      <button type="button" className="min-h-6 text-gold hover:underline" onClick={() => void form.wait(add())}>Add the enchant material's name</button>
      <span role="status" className="text-text-2">{shown && said.words}</span>
    </div>
  );
}
