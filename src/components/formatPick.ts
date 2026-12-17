// The steps of choosing a format in the Format menu (FormatControl): a dry run, then the question or the change.

/** What a pick does: the dry run (null: nothing to go on with), then one of the others. */
type PickSteps<D> = {
  dryRun: () => Promise<D | null>;
  ask: (dry: D) => void;
  apply: (dry: D) => void;
  close: () => void;
  fail: (e: unknown) => void;
};

/** One menu's picks: one at a time, and nothing once the menu closed. Every way a pick ends closes the menu or asks. */
export function formatPick() {
  let [open, picked] = [true, false];
  return {
    /** The menu is shown; what it gives back says it closed. */
    shown: () => {
      open = true;
      return () => {
        open = false;
      };
    },
    picked: () => picked,
    pick: async <D extends { lost: string[] }>(steps: PickSteps<D>): Promise<void> => {
      if (picked || !open) return;
      picked = true;
      try {
        const dry = await steps.dryRun();
        if (!open) return;
        if (!dry) steps.close();
        else if (dry.lost.length > 0) steps.ask(dry);
        else steps.apply(dry);
      } catch (e) {
        if (open) steps.fail(e);
      }
    },
  };
}
