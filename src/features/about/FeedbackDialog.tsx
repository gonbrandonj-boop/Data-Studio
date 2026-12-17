// Suggest a feature and Report a bug (sidebar): a small form that posts to a server, or offers Copy while
// no server is set up (FEEDBACK_URL in feedback.ts).
import { useState } from "react";
import { version } from "../../../package.json";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, Field, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { clearDraftIf, draftOf, FEEDBACK_URL, feedbackPayload, feedbackProblem, feedbackText, KIND_TITLE, keepDraft, osName, sendFeedback, TEXT_MAX, TITLE_MAX, type FeedbackKind } from "./feedback";

const BOX = "min-h-20 w-full resize-y rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5 text-sm text-text-0 placeholder:text-text-3 focus:border-gold/70 focus:outline-none";

type SendState = { step: "typing" | "sending" | "sent" } | { step: "failed"; error: string };

export default function FeedbackDialog({ kind, onClose }: { kind: FeedbackKind; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  // Kept outside the dialog as it is typed: Escape, the backdrop or X close it without losing a word.
  const [typed, setTyped] = useState(() => draftOf(kind));
  const { title, text, steps } = typed;
  const edit = (field: keyof typeof typed) => (e: { target: { value: string } }) => {
    const next = { ...typed, [field]: e.target.value };
    keepDraft(kind, next);
    setTyped(next);
  };
  const [state, setState] = useState<SendState>({ step: "typing" });
  const form = { title, text, steps: kind === "bug" ? steps : undefined };
  const problem = feedbackProblem(form);
  const payload = () => feedbackPayload(kind, form, version, osName(navigator.userAgent));
  const busy = state.step === "sending";

  const send = async () => {
    setState({ step: "sending" });
    const sent = form;
    try {
      await sendFeedback(FEEDBACK_URL, payload());
      // The dialog may have been closed and opened again meanwhile, and more typed: that stays.
      clearDraftIf(kind, sent);
      setState({ step: "sent" });
    } catch (e) {
      // The typed fields are their own state: a failure keeps them, to send again or copy.
      setState({ step: "failed", error: errorMessage(e) });
    }
  };
  const copy = () =>
    void navigator.clipboard.writeText(feedbackText(payload())).then(
      () => toast("ok", "Copied"),
      (e: unknown) => toast("error", `Not copied (${errorMessage(e)}): select the text and copy it by hand`),
    );

  if (state.step === "sent")
    return (
      <Modal title={KIND_TITLE[kind]} onClose={onClose} width={480} footer={<Button tone="primary" onClick={onClose}>Close</Button>}>
        <p className="text-sm text-text-1" role="status">Sent. Thank you.</p>
      </Modal>
    );

  return (
    <Modal
      title={KIND_TITLE[kind]}
      onClose={onClose}
      width={480}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>
            Cancel
          </Button>
          {FEEDBACK_URL ? (
            <Button tone="primary" disabled={!!problem || busy} title={problem ?? undefined} onClick={() => void send()}>
              {busy ? "Sending …" : state.step === "failed" ? "Send again" : "Send"}
            </Button>
          ) : (
            <Button tone="primary" disabled={!!problem} title={problem ?? undefined} onClick={copy}>
              Copy
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-3" aria-busy={busy}>
        {!FEEDBACK_URL && <p className="text-xs text-text-2">Sending is not set up yet. Copy the text and pass it on another way.</p>}
        <Field label="Title" hint={title.trim() ? undefined : "Required"}>
          <TextInput value={title} maxLength={TITLE_MAX} disabled={busy} autoFocus onChange={edit("title")} />
        </Field>
        <Field label="Description">
          <textarea className={BOX} value={text} maxLength={TEXT_MAX} disabled={busy} onChange={edit("text")} />
        </Field>
        {kind === "bug" && (
          <Field label="What you did / what happened (optional)">
            <textarea className={BOX} value={steps} maxLength={TEXT_MAX} disabled={busy} onChange={edit("steps")} />
          </Field>
        )}
        <p className="text-2xs text-text-3">Sends what you type, the version ({version}) and your OS. Nothing else.</p>
        {state.step === "failed" && (
          <p className="text-xs text-err" role="alert">
            Not sent: {state.error}. Your text is kept.
          </p>
        )}
      </div>
    </Modal>
  );
}
