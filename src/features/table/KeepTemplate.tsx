// "Keep as a template…" of the row menu: the row's values, without its key or id, kept under a name for "Create new"
// (templates.ts, session/template.rs). Nothing of the table changes. Loaded when it is asked for.
import { useState } from "react";
import { api, errorMessage, type Step } from "../../lib/api";
import { Button, Field, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { changeTemplates, MOST_NAME, withTemplate } from "./templates.ts";

/** `row`: the row's document index in the list `path`; `what`: the row in words; `thing`: what "Create new" makes here. */
export default function KeepTemplate({ tableId, path, row, what, thing, onKept, onClose }: {
  tableId: number;
  path: Step[];
  row: number;
  what: string;
  thing: string;
  onKept: (name: string) => void;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const keep = async () => {
    if (busy || !name.trim()) return;
    setBusy(true);
    try {
      const t = { name: name.trim(), row: await api.tableTemplate(tableId, path, row) };
      changeTemplates((now) => withTemplate(now, t));
      onKept(t.name);
    } catch (e) {
      setError(errorMessage(e)); // nothing was kept: the name stays to be changed
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      title="Keep as a template"
      onClose={onClose}
      width={440}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={busy || !name.trim()} onClick={() => void keep()}>Keep</Button>
        </>
      }
    >
      <form className="flex flex-col gap-3" onSubmit={(e) => (e.preventDefault(), void keep())}>
        <p className="text-sm text-text-1">
          The values of <span className="font-medium text-text-0">{what}</span> are kept under a name, without its number. Create new {thing} then offers them under Templates, in every project. The table is not changed.
        </p>
        <Field label="Name of the template">
          <TextInput autoFocus maxLength={MOST_NAME} value={name} onChange={(e) => (setName(e.target.value), setError(null))} />
        </Field>
        {error && <p role="alert" className="text-xs break-words text-err">{error}</p>}
      </form>
    </Modal>
  );
}
