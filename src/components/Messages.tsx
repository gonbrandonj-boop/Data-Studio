// The app's messages in a row of their own above the status line, where they lie over nothing. An open window takes the
// page, so they go beside it then: at the bottom left, over the bottom bar's place, on the part of the page the window
// has put out of reach (Direction D v31 has its messages at the bottom too).
import { useEffect, useRef, useState } from "react";
import { CircleAlert, CircleCheck, ClipboardCopy, Info, TriangleAlert, X } from "lucide-react";
import { useApp, type Toast } from "../stores/app";
import { drawn, staysFor, typedIn } from "./messageRules";
import { cx } from "./ui/primitives";

const ICON = { info: Info, ok: CircleCheck, warn: TriangleAlert, error: CircleAlert };
const TONE = { info: "text-info", ok: "text-ok", warn: "text-warn", error: "text-err" };
const TICK = 500;

/** When the pointer last moved or pressed: the page grows as a message leaves, and nothing may move under a click. */
let pointed = 0;

export function Messages() {
  const toasts = useApp((s) => s.toasts);
  const [all, setAll] = useState(false);
  useEffect(() => {
    const note = () => void (pointed = performance.now());
    window.addEventListener("pointermove", note);
    window.addEventListener("pointerdown", note);
    return () => {
      window.removeEventListener("pointermove", note);
      window.removeEventListener("pointerdown", note);
    };
  }, []);
  const box = useRef<HTMLDivElement>(null);
  const some = toasts.length > 0;
  // All of them run down, also those behind "n more"; none while the pointer or the keyboard is on them.
  useEffect(() => {
    if (!some) return;
    const left = new Map<number, number>();
    const timer = setInterval(() => {
      if (box.current?.matches(":hover, :focus-within")) return left.clear();
      const { toasts, dismissToast } = useApp.getState();
      for (const t of toasts) {
        const now = (left.get(t.id) ?? staysFor(t) ?? Infinity) - TICK;
        left.set(t.id, now);
        if (now <= 0 && performance.now() - pointed > 2 * TICK) dismissToast(t.id);
      }
    }, TICK);
    return () => clearInterval(timer);
  }, [some]);
  const { shown, more } = drawn(toasts, all);
  useEffect(() => {
    if (more === 0) setAll(false);
  }, [more]);
  if (toasts.length === 0) return null;
  return (
    <div
      ref={box}
      data-messages
      role="region"
      aria-label="Messages"
      className="max-h-[40vh] shrink-0 overflow-y-auto border-t border-line-strong bg-bg-2 text-sm over-footer:fixed over-footer:bottom-10 over-footer:left-2 over-footer:z-50 over-footer:max-h-[80vh] over-footer:w-[212px] over-footer:rounded-md over-footer:border over-footer:float-shadow"
    >
      {more > 0 && (
        <button type="button" aria-expanded={all} className="w-full px-3 py-1.5 text-left text-xs text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={() => setAll(!all)}>
          {all ? "Show only the newest" : `${more} more`}
        </button>
      )}
      {shown.map((t) => (
        <Message key={t.id} t={t} />
      ))}
    </div>
  );
}

function Message({ t }: { t: Toast }) {
  const dismiss = useApp((s) => s.dismissToast);
  const Icon = ICON[t.tone];
  const typed = typedIn(t.text);
  const [copied, setCopied] = useState(false);
  return (
    <div role="status" className="flex items-start gap-2.5 border-t border-line px-3 py-2 first:border-t-0">
      <Icon size={15} className={cx("mt-0.5 shrink-0", TONE[t.tone])} />
      <div className="max-h-28 min-w-0 flex-1 overflow-y-auto over-footer:max-h-60 break-words whitespace-pre-wrap text-text-0" data-selectable>
        {t.text}
      </div>
      {typed !== null && (
        <button
          type="button"
          className="flex h-5 shrink-0 items-center gap-1 rounded-xs px-1.5 text-2xs text-text-1 hover:bg-bg-4 hover:text-text-0"
          title="Copy the text that was not applied, to put it where it belongs"
          onClick={() => void navigator.clipboard.writeText(typed).then(() => setCopied(true), () => setCopied(false))}
        >
          <ClipboardCopy size={12} />
          {copied ? "Copied" : "Copy your text"}
        </button>
      )}
      <button type="button" aria-label="Dismiss" className="flex h-5 w-5 shrink-0 items-center justify-center rounded-xs text-text-3 hover:bg-bg-4 hover:text-text-0" onClick={() => dismiss(t.id)}>
        <X size={13} />
      </button>
    </div>
  );
}
