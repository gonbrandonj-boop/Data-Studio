// Suggest a feature and Report a bug: what the form sends, and where.

/** The web server that takes the forms as a JSON POST. Empty until it is known: the forms then offer Copy.
 *  Setting it also needs its origin added to `connect-src` in the CSP of src-tauri/tauri.conf.json or the app's webview refuses
 *  the request. */
export const FEEDBACK_URL: string = "";

export type FeedbackKind = "feature" | "bug";
export const TITLE_MAX = 120;
export const TEXT_MAX = 4000;
/** The sent text whole: the description, "What you did" and its heading together. */
export const SENT_MAX = 6000;
/** How long the server has to answer before the form says it was not sent. */
const SEND_MS = 15000;

/** What the person typed; `steps` is Report a bug's "what you did / what happened". */
interface FeedbackForm {
  title: string;
  text: string;
  steps?: string;
}

/** Only the typed words, the version and the OS family: no paths, user names or other personal data. */
interface FeedbackPayload {
  kind: FeedbackKind;
  title: string;
  text: string;
  version: string;
  os: string;
}

export const KIND_TITLE: Record<FeedbackKind, string> = { feature: "Suggest a feature", bug: "Report a bug" };

/** Why the form cannot go yet, or null. */
export function feedbackProblem(form: FeedbackForm): string | null {
  if (!form.title.trim()) return "Give it a title";
  if (form.title.trim().length > TITLE_MAX) return `The title is longer than ${TITLE_MAX} characters`;
  if (form.text.length > TEXT_MAX) return `The description is longer than ${TEXT_MAX} characters`;
  if ((form.steps ?? "").length > TEXT_MAX) return `"What you did" is longer than ${TEXT_MAX} characters`;
  if (sentText(form).length > SENT_MAX) return TOO_LONG;
  return null;
}

const TOO_LONG = `The description and "What you did" together are longer than ${SENT_MAX} characters`;

/** What each kind's form holds, kept for this run outside the dialog: closing it loses nothing; only "Sent" clears it. */
const drafts = new Map<FeedbackKind, Required<FeedbackForm>>();
export const draftOf = (kind: FeedbackKind): Required<FeedbackForm> => drafts.get(kind) ?? { title: "", text: "", steps: "" };
export const keepDraft = (kind: FeedbackKind, form: Required<FeedbackForm>) => void drafts.set(kind, form);
export const clearDraft = (kind: FeedbackKind) => void drafts.delete(kind);
/** After a send that ended late: the draft goes only if it is still what was sent, never words typed since. */
export const clearDraftIf = (kind: FeedbackKind, sent: FeedbackForm) => {
  const now = draftOf(kind);
  if (now.title === sent.title && now.text === sent.text && now.steps === (sent.steps ?? now.steps)) clearDraft(kind);
};

function sentText(form: FeedbackForm): string {
  const steps = form.steps?.trim();
  return form.text.trim() + (steps ? `\n\nWhat I did / what happened:\n${steps}` : "");
}

export function feedbackPayload(kind: FeedbackKind, form: FeedbackForm, version: string, os: string): FeedbackPayload {
  return { kind, title: form.title.trim(), text: sentText(form), version, os };
}

/** The OS family from the webview's user agent, never the agent itself. */
export function osName(userAgent: string): string {
  if (/Windows/i.test(userAgent)) return "windows";
  if (/Mac OS X|Macintosh/i.test(userAgent)) return "macos";
  if (/Linux|X11/i.test(userAgent)) return "linux";
  return "other";
}

/** The form as plain text, for Copy while no server is set up. */
export function feedbackText(p: FeedbackPayload): string {
  return `${KIND_TITLE[p.kind]}: ${p.title}\n\n${p.text}\n\n(version ${p.version}, ${p.os})`.replace(/\n{3,}/g, "\n\n");
}

/** POSTs the payload as JSON over https, following no redirect; throws when there is no address, the text is too long,
 *  the server is silent for 15 s or says no. */
export async function sendFeedback(url: string, payload: FeedbackPayload, send: typeof fetch = fetch): Promise<void> {
  if (!url) throw new Error("Sending is not set up yet");
  if (!URL.canParse(url) || new URL(url).protocol !== "https:") throw new Error("The feedback address must be an https address");
  if (payload.text.length > SENT_MAX) throw new Error(TOO_LONG);
  const init: RequestInit = { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(payload), redirect: "error", signal: AbortSignal.timeout(SEND_MS) };
  const res = await send(url, init).catch((e: unknown) => {
    throw e instanceof DOMException && e.name === "TimeoutError" ? new Error(`The server did not answer within ${SEND_MS / 1000} s`) : e;
  });
  if (!res.ok) throw new Error(`The server answered ${res.status}`);
}
