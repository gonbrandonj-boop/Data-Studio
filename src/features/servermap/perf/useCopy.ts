// Copies what was measured as text, and says whether it went: a clipboard that refuses is not passed over in silence.
import { errorMessage } from "../../../lib/api";
import { useApp } from "../../../stores/app";

export function useCopy(): (text: string) => void {
  const toast = useApp((s) => s.toast);
  return (text) => {
    const clipboard: Clipboard | undefined = navigator.clipboard;
    if (!clipboard) return void toast("warn", "Not copied: this window has no clipboard to copy to.");
    clipboard.writeText(text).then(
      () => toast("ok", "What was measured is on the clipboard."),
      (x: unknown) => toast("warn", `Not copied: ${errorMessage(x)}`),
    );
  };
}
