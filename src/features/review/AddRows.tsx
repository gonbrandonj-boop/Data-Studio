// The changed records the database has no row for, in Review changes: whether a save adds each one's row, and the
// database's row its other columns are taken from. Off until ticked: a save adds no row it was not asked to.
import { cx } from "../../components/ui/primitives";
import { modelShown, type MissingRow } from "./rules";

/** The columns named in the note; the rest are in its tooltip. */
const NAMED = 6;

interface Props {
  rows: readonly MissingRow[];
  table: string;
  /** The database's columns the client's file has no value for. */
  unpaired: readonly string[];
  /** The server's database is one of the targets. */
  target: boolean;
  on: ReadonlySet<number>;
  /** The model rows typed, by the client table's row. */
  models: Readonly<Record<number, string>>;
  schemaId: string;
  disabled: boolean;
  onToggle: (row: number, on: boolean) => void;
  onModel: (row: number, typed: string) => void;
}

export function AddRows({ rows, table, unpaired, target, on, models, schemaId, disabled, onToggle, onModel }: Props) {
  if (!rows.length) return null;
  const others = unpaired.length;
  const named = unpaired.slice(0, NAMED).join(", ") + (others > NAMED ? `, and ${others - NAMED} more` : "");
  return (
    <section>
      <h3 className="mb-1 text-sm font-medium text-text-0">Not in {table} yet</h3>
      <p className="mb-1 text-text-2">
        A save changes only rows the database has. Tick a record to add its row in the same save: the values the client's file holds are the client's.
        {others > 0 && <span title={unpaired.join(", ")}> The file has no value for {others} of the columns of {table} ({named}): the new row takes them from the row named as its model, or they are left to the database.</span>}
      </p>
      <ul className="rounded-sm border border-line">
        {rows.map((r) => {
          const ticked = target && on.has(r.row), model = modelShown(r.adds, models[r.row], schemaId);
          const keys = r.adds.map((a) => a.key);
          return (
            <li key={r.row} className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line px-2 py-1.5 text-text-0 first:border-t-0">
              <label className={cx("flex min-w-0 items-center gap-2", !target && "text-text-3")} title={target ? undefined : "Tick the server's database above first"}>
                <input type="checkbox" aria-label={`Add ${r.name} to ${table}`} className="accent-gold" checked={ticked} disabled={disabled || !target} onChange={(e) => onToggle(r.row, e.target.checked)} />
                <span className="truncate">Add {r.name}</span>
                <span className="shrink-0 font-mono text-text-2">{keys.length === 1 ? keys[0] : `${keys.length} rows, ${keys[0]} to ${keys.at(-1)}`}</span>
              </label>
              {ticked && others > 0 && (
                <label className="flex items-center gap-1.5 text-text-2">
                  like row
                  <input
                    aria-label={`Model row for ${r.name}`}
                    className="h-6 w-24 rounded-sm border border-line-strong bg-bg-2 px-1.5 font-mono text-xs text-text-0"
                    value={model}
                    placeholder="none"
                    spellCheck={false}
                    disabled={disabled}
                    onChange={(e) => onModel(r.row, e.target.value)}
                  />
                </label>
              )}
              {ticked && others > 0 && !model.trim() && <span className="text-warn">No model: those columns are left to the database, which gives its own defaults or refuses the row.</span>}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
