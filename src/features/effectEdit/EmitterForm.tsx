// The values of one emitter: what its pictures look like, where they are born and how they move.

import { useState, type FormEvent, type ReactNode } from "react";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { Button, IconButton, TextInput } from "../../components/ui/primitives";
import { drawnAs, rowsOf, withRecord, withRows, type EditRecord, type Values } from "./edits.ts";
import { GROUPS, otherOf, type FieldOf } from "./fields.ts";
import { Choice, FieldRow } from "./Inputs";
import { Keys } from "./Keys";

const LISTS = ["colorKeys", "sizeKeys", "velocityKeys"] as const;
/** The blends by what they look like: source, destination. */
const USUAL: [string, number, number][] = [["Adds light", 4, 1], ["See-through", 4, 5]];
const PATH: FieldOf = { field: "meshAnimation", label: "The mesh is only a path", kind: "flag", hint: "On: flat pictures, born along the mesh's movement. Off: each picture is the mesh." };

const Line = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="grid grid-cols-[150px_minmax(0,1fr)] items-center gap-x-3">
    <span className="text-xs text-text-1">{label}</span>
    {children}
  </div>
);

interface Props {
  values: Values;
  /** The effect as its file has it. */
  file: Values;
  index: number;
  /** The effect with another value; `mark` is the same while one box is typed in. */
  onChange: (values: Values, mark?: string) => void;
  /** Looks a texture up and adds its name to the file's; false: it was not added. */
  onTexture: (name: string) => Promise<boolean>;
}

export function EmitterForm({ values, file, index, onChange, onTexture }: Props) {
  const record = values.records[index]!;
  const put = (field: keyof EditRecord, value: number | number[], mark: string) => onChange(withRecord(values, index, { [field]: value }), `${index}.${mark}`);
  const row = (of: FieldOf) => <FieldRow key={`${of.field}.${of.at}`} of={of} record={record} own={file.records[index]!} onValue={put} />;
  const usual = USUAL.findIndex(([, s, d]) => record.sourceBlend === s && record.destinationBlend === d);
  return (
    <div className="flex flex-col gap-4 divide-y divide-line *:pb-4 *:last:pb-0">
      {LISTS.map((list) => (
        <Keys key={list} list={list} rows={rowsOf(record, list)} onRows={(rows, mark) => onChange(withRows(values, index, list, rows), mark && `${index}.${mark}`)} />
      ))}
      {GROUPS.map(({ title, fields }) => (
        <section key={title} aria-label={title} className="flex flex-col gap-1.5">
          <h4 className="mb-1 text-sm font-semibold text-text-0">{title}</h4>
          {title === "Picture" && (
            <>
              <Textures values={values} ids={record.textureIds} onIds={(textureIds) => onChange(withRecord(values, index, { textureIds }))} onTexture={onTexture} />
              <Line label="Mesh">
                <Choice label="Mesh" value={record.meshIndex} options={[[-1, "None: flat pictures"], ...values.meshes.map((m, i): [number, string] => [i, `${i} ${m}`])]} onValue={(n) => put("meshIndex", n, "meshIndex")} />
              </Line>
              {record.meshIndex >= 0 && row(PATH)}
              <Line label="Blend">
                <Choice
                  label="Blend"
                  value={usual}
                  options={[...USUAL.map(([name], i): [number, string] => [i, name]), [-1, "As the two below say"]]}
                  onValue={(i) => USUAL[i] && onChange(withRecord(values, index, { sourceBlend: USUAL[i][1], destinationBlend: USUAL[i][2] }))}
                />
              </Line>
            </>
          )}
          {fields.map(row)}
          {title === "Picture" && !drawnAs(record.sourceBlend, record.destinationBlend) && <p className="text-2xs text-warn">The game has no such blend: it does not draw this emitter.</p>}
        </section>
      ))}
      <details>
        <summary className="cursor-pointer text-sm font-semibold text-text-1 hover:text-text-0">Other values</summary>
        <p className="my-1.5 text-2xs text-text-3">What these do is not fully known. A save keeps them as they are unless you change them.</p>
        <div className="flex flex-col gap-1.5">{otherOf(values.signature).map(row)}</div>
      </details>
    </div>
  );
}

/** The textures a picture shows one after another, out of those the file names. */
function Textures({ values, ids, onIds, onTexture }: { values: Values; ids: number[]; onIds: (ids: number[]) => void; onTexture: Props["onTexture"] }) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const options = values.textures.map((t, i): [number, string] => [i, `${i} ${t}`]);
  const swap = (a: number, b: number) => ids.map((id, i) => (i === a ? ids[b]! : i === b ? ids[a]! : id));
  const add = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    if (await onTexture(name.trim())) setName("");
    setBusy(false);
  };
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between text-xs text-text-1">
        Textures, one after another
        <Button tone="ghost" icon={Plus} disabled={!options.length} onClick={() => onIds([...ids, ids.at(-1) ?? 0])}>
          Add one
        </Button>
      </div>
      {!ids.length && <p className="text-2xs text-text-3">None.</p>}
      {ids.map((id, i) => (
        <div key={i} className="flex items-center">
          <Choice label={`Texture ${i + 1}`} value={id} options={options} onValue={(n) => onIds(ids.map((was, k) => (k === i ? n : was)))} />
          <IconButton icon={ArrowUp} label={`Texture ${i + 1} earlier`} disabled={i === 0} onClick={() => onIds(swap(i, i - 1))} />
          <IconButton icon={ArrowDown} label={`Texture ${i + 1} later`} disabled={i === ids.length - 1} onClick={() => onIds(swap(i, i + 1))} />
          <IconButton icon={Trash2} label={`Remove texture ${i + 1}`} onClick={() => onIds(ids.filter((_, k) => k !== i))} />
        </div>
      ))}
      <form className="flex items-center gap-1.5" onSubmit={(e) => void add(e)}>
        <TextInput aria-label="Another texture of the client, by file name" placeholder="Another texture, by file name" className="min-w-0 flex-1" value={name} onChange={(e) => setName(e.target.value)} />
        <Button type="submit" disabled={busy || !name.trim()}>
          Add to the list
        </Button>
      </form>
    </div>
  );
}
