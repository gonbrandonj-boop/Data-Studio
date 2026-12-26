// The text editor of an old client's .txt, .ini, .cfg, .xml, .fx, .lua, .json and .sql files, with a
// word wrap switch, the changes against the file as read, a note when JSON or XML does not parse, Find (Ctrl+F) and a
// hex view. An Excel-style XML config table (data\ExcelXml) opens as a table of its sheets first (WorkbookView), whose
// changes are changes of this text. A script is shown as text only: nothing here runs it. A file in data.saf saves into the client's change list; one beside
// data.sah (the "Client folder") is written in place once asked, the old one kept in the client's place. Every line not
// edited saves back byte for byte, in the file's own encoding; a character it cannot store is refused, naming its line.

import { useCallback, useEffect, useRef, useState } from "react";
import { FileText, Lock, Save } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { textApi, type Shown, type TextAt, type TextFile } from "../../lib/legacy/textApi";
import { ASKS, useSaver, type Say } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { Badge, Button, EmptyState, Switch, cx } from "../../components/ui/primitives";
import { CodeEditor } from "../../components/CodeEditor";
import { useFront } from "../../components/paneFocus";
import { localStamp } from "./extract";
import HexView from "./HexView";
import WorkbookView from "./WorkbookView";
import { readBook } from "./workbook";
import { CHECKED_CHARACTERS, jsonProblem, problemWords, textLanguage, xmlProblemOf, type TextProblem } from "./text";
import { SERVER_AT_START } from "./route";

const UNSAVED = "edits that are not saved";
/** A text is parsed this long after the last key. */
const CHECK_AFTER_MS = 400;

/** The text as saved or read, and the bytes, index and encoding it was read from: a save over others is refused. */
interface Base extends Shown {
  text: string;
}

/** What a tab left keeps: the typed text and its base. */
interface Draft extends Base {
  typed: string;
  /** The place the text was typed at (`atKey`): another one when Refresh moved the file since. */
  at?: string;
}

/** Why a server file is not saved on a live game's PC; the save itself refuses it too. */
const liveRefusal = (name: string) =>
  `${name} was not saved: this PC runs the live game, so saves into the old server's Data folder are refused. What you typed is still here. Switch "This PC runs the live game" off on the Server root only on a PC that runs no live game.`;

export default function TextEditor({ tabKey, archiveId, at }: { tabKey: string; archiveId: number; at: TextAt }) {
  const [file, setFile] = useState<TextFile | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [text, showText] = useState("");
  const [base, setBase] = useState<Base | null>(null);
  const [wrap, setWrap] = useState(true);
  const [hex, setHex] = useState(false);
  /** The file read as an Excel-style XML table when it was opened: it has a table view, shown first. */
  const [bookable, setBookable] = useState(false);
  const [table, setTable] = useState(false);
  const [changes, setChanges] = useState(false);
  const [problem, setProblem] = useState<TextProblem | null>(null);
  const [busy, setBusy] = useState(false);
  const textRef = useRef(text); // the newest text: a save, or leaving the tab, can come before it is rendered
  const baseRef = useRef(base);
  baseRef.current = base;
  const setText = useCallback((t: string) => showText((textRef.current = t)), []);
  const { toast, askConfirm } = useApp.getState();
  const atKey = JSON.stringify(at);

  useEffect(() => {
    let live = true;
    textApi
      .open(archiveId, at)
      .then((f) => {
        if (!live) return;
        const left = useApp.getState().drafts[tabKey] as Draft | undefined;
        setFile(f);
        // A tab that followed its file (by name) to another place takes the listing it is read in now,
        // when the file holds the bytes typed over; else a save stays refused, as before.
        const moved = left?.at !== undefined && left.at !== atKey && left.sha256 === f.sha256;
        setBase(left ? { text: left.text, sha256: left.sha256, seen: moved ? f.seen : left.seen, encoding: left.encoding, page: left.page } : { text: f.text, sha256: f.sha256, seen: f.seen, encoding: f.encoding, page: f.page });
        setText(left ? left.typed : f.text);
        const book = textLanguage(f.name) === "xml" && !("not" in readBook(left ? left.typed : f.text));
        setBookable(book);
        setTable(book);
        if (!left) return;
        useApp.getState().setDraft(tabKey, null, UNSAVED);
        if (left.sha256 !== f.sha256 || left.page !== f.page) useApp.getState().toast("warn", `${f.name} changed since you typed in it${left.sha256 === f.sha256 ? ` (the code page: it now reads as ${f.encoding})` : ""}: a save over it is refused. Copy what you typed, close the tab and open the file again.`, "message");
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, atKey, tabKey]);

  const dirty = base !== null && text !== base.text;
  // JSON and XML are parsed a moment after the last key: a text that does not parse is said, never refused.
  const language = file ? textLanguage(file.name) : "text";
  useEffect(() => {
    if ((language !== "json" && language !== "xml") || text.length > CHECKED_CHARACTERS) return setProblem(null);
    const timer = window.setTimeout(() => {
      if (language === "json") return setProblem(jsonProblem(text));
      setBookable(!("not" in readBook(text))); // a text put right as text gets its table view, one broken loses it
      const parsed = new DOMParser().parseFromString(text, "application/xml");
      setProblem(xmlProblemOf(parsed.querySelector("parsererror")?.textContent));
    }, CHECK_AFTER_MS);
    return () => window.clearTimeout(timer);
  }, [language, text]);
  useEffect(() => {
    if (base) useApp.getState().setPending(tabKey, dirty ? UNSAVED : null);
  }, [base, dirty, tabKey]);

  // Leaving the tab: what was typed is kept for it, with the bytes it was typed over.
  useEffect(
    () => () => {
      const b = baseRef.current;
      if (b && textRef.current !== b.text) useApp.getState().setDraft(tabKey, { ...b, typed: textRef.current, at: atKey } satisfies Draft, UNSAVED);
    },
    [tabKey, atKey],
  );

  /** `all`: Save all runs it, which asks nothing and is told here how it ended. */
  const save = useCallback((all?: Say): void | Promise<boolean> => {
    const b = baseRef.current;
    if (!file || !b || busy) return;
    const typed = textRef.current;
    const run = async (say: Say = toast): Promise<boolean> => {
      setBusy(true);
      try {
        const r = await textApi.save(archiveId, at, { seen: b.seen, sha256: b.sha256, encoding: b.encoding, page: b.page }, typed, localStamp(new Date()));
        setBase({ ...b, text: typed, sha256: r.sha256 });
        // This tab shows what it saved: only the list is kept, no tab on the file is opened anew.
        if (r.changes) keepChanges({ ...r.changes, replaced: [] });
        say("ok", r.message);
        return true;
      } catch (e) {
        say("error", `${file.name} was not saved. What you typed is still here. ${errorMessage(e)}`, "message");
        return false;
      } finally {
        setBusy(false);
      }
    };
    if (all) return "entry" in at ? run(all) : void all("warn", ASKS);
    if ("entry" in at) return void run();
    const server = "server" in at; // A file of the old server's Data folder
    const ask = () =>
      askConfirm({
        title: server ? `Save ${file.name} in the old server's Data folder?` : `Save ${file.name} beside data.sah?`,
        text: `${file.name} in the ${server ? "server's" : "client's"} folder is written over at once, in ${b.encoding}. The file as it is now is kept in the client's place first.${server ? ` ${SERVER_AT_START}` : ""}`,
        yes: "Save file",
        onYes: () => void run(),
      });
    if (!server) return ask();
    // On a live game's PC the save is refused at once, not asked about first.
    void api.prefsGet().then((p) => (p.liveGamePc ? toast("error", liveRefusal(file.name), "message") : ask()), ask);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, atKey, file, busy]);
  useSaver(file && base && !busy ? tabKey : null, async (say) => {
    if (textRef.current === baseRef.current?.text) return true;
    if (file?.readOnly) return say("warn", file.readOnly), false;
    return (await save(say)) ?? false;
  });

  // Ctrl+S saves.
  const front = useFront();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // Another tab is in front: Ctrl+S is that one's.
      if (!front()) return;
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (baseRef.current && textRef.current !== baseRef.current.text && !file?.readOnly) void save();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [save, file]);

  if (error) return <EmptyState icon={FileText} title="The file could not be opened">{error}</EmptyState>;
  if (!file || !base) return <EmptyState icon={FileText} title="Opening the file…" />;
  const entry = "entry" in at;
  const server = "server" in at;

  return (
    <div className="flex h-full flex-col">
      <div className="studio-toolstrip flex min-h-11 shrink-0 items-center gap-2 border-b border-line px-3">
        <span className="min-w-0 truncate font-mono text-sm text-text-0" title={file.name}>
          {file.name}
        </span>
        <Badge title="How the file's bytes are read and written back">{file.encoding}</Badge>
        {file.staged && <Badge tone="info" title="The file shows its copy in the change list, not the client's">In the change list</Badge>}
        {!entry && <Badge title={server ? "In the old server's Data folder: a save writes it in place" : "Beside data.sah: a save writes it in place"}>{server ? "Server folder" : "Client folder"}</Badge>}
        {file.readOnly && <Badge tone="warn">Read only</Badge>}
        {dirty && <Badge tone="gold">Unsaved edits</Badge>}
        {problem && !hex && !(table && bookable) && (
          <Badge tone="warn" title={problemWords(language, problem).title}>
            {problemWords(language, problem).text}
          </Badge>
        )}
        <div className="flex-1" />
        {bookable && (
          <Switch on={table} onChange={setTable} disabled={hex} title="Show the sheets as a table, as the game reads them: row 2 names the columns, the records start at row 3. Off: the file's text">
            Table
          </Switch>
        )}
        <Switch on={changes} onChange={setChanges} disabled={hex || (table && bookable)} title="Show what you typed against the file as it was read: the old lines above the new, each with Put back">
          Changes
        </Switch>
        <Switch on={wrap} onChange={setWrap} disabled={hex || (table && bookable)} title="Long lines wrap at the edge of the editor">
          Word wrap
        </Switch>
        <Switch on={hex} onChange={setHex} title="Show the file's bytes in hex, as they are saved now">
          Hex
        </Switch>
        {!(table && bookable) && <span className="text-2xs text-text-3">Ctrl+F finds</span>}
        <div className="mx-1 h-4 w-px bg-line-strong" />
        <Button
          tone="tinted"
          icon={Save}
          disabled={busy || !dirty || !!file.readOnly}
          onClick={() => void save()}
          title={entry ? "Keep it in the client's change list; Save on the client writes it into data.saf (Ctrl+S)" : `Write it ${server ? "in the old server's Data folder" : "beside data.sah"}; the old file is kept in the client's place (Ctrl+S)`}
        >
          {entry ? "Save to change list" : "Save file"}
        </Button>
      </div>
      {file.readOnly && (
        <p className="flex shrink-0 gap-1.5 border-b border-line bg-bg-1 px-4 py-2 text-xs leading-relaxed text-text-2">
          <Lock size={13} className="mt-0.5 shrink-0 text-warn" />
          {file.readOnly}
        </p>
      )}
      <div className={cx("min-h-0 flex-1", !wrap && "[&_.cm-lineWrapping]:shrink-0! [&_.cm-lineWrapping]:break-normal! [&_.cm-lineWrapping]:whitespace-pre!")}>
        {hex ? (
          <HexView archiveId={archiveId} at={at} />
        ) : table && bookable ? (
          <WorkbookView text={text} readOnly={!!file.readOnly} onChange={setText} />
        ) : (
          <CodeEditor value={text} language={language} readOnly={!!file.readOnly} onChange={setText} place={tabKey} against={changes ? base.text : null} />
        )}
      </div>
    </div>
  );
}
