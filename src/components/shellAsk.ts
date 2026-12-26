// What a command asks of a part of the shell that opens its own window: Quick edit, Save all, About, the two feedback
// forms, Check for updates, and Home's two tools. The part that owns the window takes the ask and opens it, as its own
// button would; nothing is opened from here.
import { useEffect } from "react";
import { create } from "zustand";

export type ShellAsk = "find" | "quick" | "saveAll" | "about" | "feature" | "bug" | "updates" | "sdata" | "fromWindows" | "layouts" | "documents" | "shortcuts";

const useShellAsk = create<{ asked: { what: ShellAsk; n: number } | null }>(() => ({ asked: null }));
let asks = 0;

/** Asks the part that owns `what` to open it. An ask waits for its part: Home's tools open once Home is in front. */
export const askShell = (what: ShellAsk): void => useShellAsk.setState({ asked: { what, n: ++asks } });

/** Runs `open` when `what` is asked for, once for each ask. */
export function useShellAsked(what: ShellAsk, open: () => void): void {
  const n = useShellAsk((s) => (s.asked?.what === what ? s.asked.n : 0));
  useEffect(() => {
    if (!n) return;
    useShellAsk.setState({ asked: null });
    open();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once for each ask
  }, [n]);
}
