// The moving buildings of one map as its picture keeps them: every MANI row's state under the rule of the motion it
// names, stepped by the page's clock as the game steps them (maniMotion.ts). Pure: the files are read by clientScene.ts.

import { motionFile, type Placement } from "../clientModels.ts";
import { maniMatrix, started, stepped, type ManiRule, type ManiState } from "./maniMotion.ts";

/** A MANI row: the motion it names, by its index in the map's motion names. */
type Row = { animation: number };

export class Moving {
  private files: string[] = [];
  private states: (ManiState | undefined)[] = [];
  /** By file: a motion's rule once it is read, null when the client has none or it does not read. */
  private rules = new Map<string, ManiRule | null>();
  /** A step was taken since the rows last stood at their start. */
  private left = false;

  /** The map's MANI rows and motion names as they are now. A row that names the motion it named before keeps its state;
   *  another starts again. Gives the motion files not asked for yet, and whether a row's motion changed. */
  follow(rows: readonly Row[], names: readonly string[]): { unread: string[]; changed: boolean } {
    const files = rows.map((r) => (names[r.animation] ? motionFile(names[r.animation]!) : ""));
    const changed = files.length !== this.files.length || files.some((f, i) => f !== this.files[i]);
    this.states = files.map((f, i) => (f === this.files[i] ? this.states[i] : undefined));
    this.files = files;
    const unread = [...new Set(files)].filter((f) => f !== "" && !this.rules.has(f));
    return { unread, changed };
  }

  /** The motion `file` has been read (`rule`), or the client has none that reads (null). It is not asked for again. */
  learn(file: string, rule: ManiRule | null): void {
    this.rules.set(file, rule);
  }

  /** The scene matrix of row `row`'s building at `placement` now. null: nothing is drawn, because its motion is not read
   *  yet, the client has none (the game passes such a row over), or the motion gives no place. */
  matrix(row: number, placement: Placement): number[] | null {
    const rule = this.rules.get(this.files[row] ?? "");
    if (!rule) return null;
    return maniMatrix(rule, (this.states[row] ??= started(rule)), placement);
  }

  /** A frame of `ms` milliseconds: every row whose motion is read takes it. True when one of them took a step. */
  step(ms: number): boolean {
    let any = false;
    this.files.forEach((file, i) => {
      const rule = this.rules.get(file);
      if (rule && stepped(rule, (this.states[i] ??= started(rule)), ms)) any = true;
    });
    if (any) this.left = true;
    return any;
  }

  /** Every row stands as the game starts it. True when one of them had left its start. */
  restart(): boolean {
    const had = this.left;
    this.left = false;
    this.states = this.files.map(() => undefined);
    return had;
  }

  /** Whether a row's motion is read and does anything: the clock runs only then. */
  moves(): boolean {
    return this.files.some((file) => ((m) => !!m && (m.swing !== 0 || m.spin !== 0 || m.orbit !== 0 || m.move !== 0))(this.rules.get(file)));
  }

  /** How many rows have a motion that is read, of how many name one. Not how many are drawn: a row may be hidden, name
   *  no building, or have a motion that gives no place (`Places.drawn` counts what the picture holds). */
  /** How many rows name one of `files` (the motions being read now). */
  naming(files: ReadonlySet<string>): number {
    return this.files.filter((f) => files.has(f)).length;
  }

  counts(): { read: number; named: number } {
    const named = this.files.filter((f) => f !== "");
    return { read: named.filter((f) => this.rules.get(f)).length, named: named.length };
  }
}
