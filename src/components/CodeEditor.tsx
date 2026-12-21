// A CodeMirror 6 text editor in the studio's theme: the document is edited as text, so comments, key order and
// formatting stay exactly as written.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { defaultKeymap, history, historyField, historyKeymap, indentWithTab } from "@codemirror/commands";
import { json } from "@codemirror/lang-json";
import { xml } from "@codemirror/lang-xml";
import { HighlightStyle, StreamLanguage, bracketMatching, foldGutter, indentOnInput, syntaxHighlighting } from "@codemirror/language";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { properties } from "@codemirror/legacy-modes/mode/properties";
import { msSQL } from "@codemirror/legacy-modes/mode/sql";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { unifiedMergeView } from "@codemirror/merge";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { Annotation, Compartment, EditorSelection, EditorState, Transaction, type Extension } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  rectangularSelection,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import { useCodeFont, type CodeFont } from "../lib/codeFont.ts";
import { hlsl } from "./hlslMode.ts";
import { useTheme } from "../lib/useTheme.ts";

/** Each text's cursor, undo history and scroll position, kept while its tab is not shown; used again only on the same text. */
const places = new Map<string, { text: string; state: unknown; scroll: ReturnType<EditorView["scrollSnapshot"]> }>();

/** Marks a document swap made from outside (reload, revert): not undoable, not reported as an edit. */
const External = Annotation.define<boolean>();

/** The document's own line separator, so the text reads back byte for byte (CodeMirror joins lines with "\n" by
 * default, which would rewrite a CRLF file). A file with mixed endings keeps its lone LFs inside lines. */
function lineSeparatorOf(text: string): "\r\n" | "\n" {
  return text.includes("\r\n") ? "\r\n" : "\n";
}

type CodeLanguage = "toml" | "ini" | "json" | "xml" | "lua" | "sql" | "fx" | "text";

const themeSpec = {
  "&": { height: "100%", backgroundColor: "var(--color-bg-0)", color: "var(--color-text-0)" },
  ".cm-content": { caretColor: "var(--color-gold-strong)", padding: "6px 0" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--color-gold-strong)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
    backgroundColor: "color-mix(in oklab, var(--color-gold) 28%, transparent) !important",
  },
  ".cm-gutters": { backgroundColor: "var(--color-bg-1)", color: "var(--color-text-3)", border: "none", borderRight: "1px solid var(--color-line)" },
  ".cm-activeLine": { backgroundColor: "color-mix(in oklab, var(--color-bg-3) 60%, transparent)" },
  ".cm-activeLineGutter": { backgroundColor: "var(--tint)", color: "var(--text-color-gold)", boxShadow: "inset 2px 0 var(--background-color-gold)" },
  ".cm-foldPlaceholder": { backgroundColor: "var(--color-bg-3)", border: "none", color: "var(--color-text-2)" },
  ".cm-panels": { backgroundColor: "var(--raised)", color: "var(--color-text-0)", borderTop: "1px solid var(--color-line)" },
  ".cm-searchMatch": { backgroundColor: "color-mix(in oklab, var(--color-info) 30%, transparent)" },
  ".cm-searchMatch-selected": { backgroundColor: "color-mix(in oklab, var(--color-gold) 40%, transparent)" },
  ".cm-textfield": { backgroundColor: "var(--color-bg-2)", border: "1px solid var(--color-line-strong)", color: "var(--color-text-0)" },
  ".cm-button": { backgroundImage: "none", backgroundColor: "var(--color-bg-3)", border: "1px solid var(--color-line-strong)", color: "var(--color-text-0)" },
  // The changes against the text as read: what was there (struck out above), what is there now, and Put back.
  ".cm-deletedChunk": { backgroundColor: "color-mix(in oklab, var(--color-err) 12%, transparent)", paddingLeft: "6px" },
  ".cm-deletedChunk .cm-deletedText": { backgroundColor: "color-mix(in oklab, var(--color-err) 30%, transparent)" },
  ".cm-changedLine, .cm-insertedLine": { backgroundColor: "color-mix(in oklab, var(--color-ok) 12%, transparent) !important" },
  ".cm-changedText": { background: "color-mix(in oklab, var(--color-ok) 30%, transparent)" },
  ".cm-changeGutter .cm-changedLineGutter": { background: "var(--color-ok)" },
  ".cm-changeGutter .cm-deletedLineGutter": { background: "var(--color-err)" },
  ".cm-chunkButtons button": { backgroundColor: "var(--color-bg-3)", border: "1px solid var(--color-line-strong)", borderRadius: "3px", color: "var(--color-text-0)", cursor: "pointer", fontSize: "11px", padding: "0 6px" },
};

/** The one button of a changed stretch: Put back gives it the text as it was read. The view's other button (take the
 *  typed text as the text read) has no meaning here, so it is an empty mark. */
function chunkButton(type: "reject" | "accept", action: (e: MouseEvent) => void): HTMLElement {
  if (type === "accept") return document.createElement("span");
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = "Put back";
  button.title = "Give these lines back the text they had when the file was read";
  button.onmousedown = action;
  return button;
}

/** The editor showing what differs from `original` (null: nothing shown). */
const changesAgainst = (original: string | null | undefined): Extension =>
  original == null ? [] : unifiedMergeView({ original, mergeControls: chunkButton, syntaxHighlightDeletions: false });
// CodeMirror's own defaults (selection, panels, tooltips) differ for a dark theme, so the flag follows the app's theme.
const editorTheme = (dark: boolean, { font, size }: CodeFont): Extension =>
  EditorView.theme(
    {
      ...themeSpec,
      "&": { ...themeSpec["&"], fontSize: `${size}px` },
      ".cm-scroller": { fontFamily: font ? `"${font}", var(--font-mono)` : "var(--font-mono)", lineHeight: "1.6" },
    },
    { dark },
  );

const highlight = HighlightStyle.define([
  { tag: [t.comment, t.lineComment, t.blockComment], color: "var(--color-text-3)", fontStyle: "italic" },
  { tag: [t.keyword, t.heading, t.className, t.namespace], color: "var(--color-gold-strong)" },
  { tag: [t.propertyName, t.attributeName, t.definition(t.variableName)], color: "var(--color-info)" },
  // A language's own types and functions (float4x4, mul; a SQL type; a Lua library name).
  { tag: [t.typeName, t.standard(t.variableName), t.standard(t.name)], color: "var(--color-info)" },
  { tag: [t.string, t.special(t.string)], color: "var(--color-ok)" },
  { tag: [t.number, t.bool, t.atom, t.null], color: "var(--color-warn)" },
  { tag: [t.tagName], color: "var(--color-err)" },
  { tag: [t.operator, t.punctuation, t.bracket, t.separator], color: "var(--color-text-2)" },
  { tag: t.invalid, color: "var(--color-err)" },
]);

function language(lang: CodeLanguage): Extension {
  switch (lang) {
    case "toml":
      return StreamLanguage.define(toml);
    case "ini":
      return StreamLanguage.define(properties);
    case "json":
      return json();
    case "xml":
      return xml();
    case "lua":
      return StreamLanguage.define(lua);
    case "sql":
      return StreamLanguage.define(msSQL);
    case "fx":
      return StreamLanguage.define(hlsl);
    default:
      return [];
  }
}

export function CodeEditor({
  value,
  language: lang,
  readOnly = false,
  onChange,
  place,
  against = null,
}: {
  value: string;
  language: CodeLanguage;
  readOnly?: boolean;
  onChange: (text: string) => void;
  /** The text to show changes against (the file as read); null shows none. */
  against?: string | null;
  /** The name this text's cursor, undo history and scroll position are kept under. */
  place: string;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  // The document's line separator, fixed when it is opened (or replaced from outside); edits never change it.
  const [separator, setSeparator] = useState<"\r\n" | "\n">(() => lineSeparatorOf(value));
  const onChangeRef = useRef(onChange);
  const readOnlyCompartment = useRef(new Compartment());
  const themeCompartment = useRef(new Compartment());
  const changesCompartment = useRef(new Compartment());
  const againstRef = useRef(against);
  againstRef.current = against;
  const [appTheme] = useTheme();
  const darkRef = useRef(appTheme === "dark");
  darkRef.current = appTheme === "dark";
  const codeFont = useCodeFont();
  const fontRef = useRef(codeFont);
  fontRef.current = codeFont;
  onChangeRef.current = onChange;

  useEffect(() => {
    if (!host.current) return;
    const was = places.get(place)?.text === value ? places.get(place) : undefined;
    const config = {
      extensions: [
        EditorState.lineSeparator.of(separator),
        // With an explicit separator only that exact sequence splits lines, so pasted or typed text using another line
        // ending is rewritten to the document's own (outside replacements are kept exactly as given).
        EditorState.transactionFilter.of((tr) => {
          if (!tr.docChanged || tr.annotation(External)) return tr;
          let foreign = false;
          tr.changes.iterChanges((_fa, _ta, _fb, _tb, ins) => {
            const s = ins.sliceString(0, ins.length, separator);
            if (s.replaceAll(separator, "").search(/[\r\n]/) >= 0) foreign = true;
          });
          if (!foreign) return tr;
          const specs: { from: number; to: number; insert: string }[] = [];
          tr.changes.iterChanges((fa, ta, _fb, _tb, ins) => {
            specs.push({ from: fa, to: ta, insert: ins.sliceString(0, ins.length, separator).replace(/\r\n|\r|\n/g, separator) });
          });
          const changes = tr.startState.changes(specs);
          // The cursor goes where the original edit would have put it: after the inserted text.
          const head = changes.mapPos(tr.startState.selection.main.head, 1);
          return {
            changes,
            selection: EditorSelection.cursor(head),
            scrollIntoView: tr.scrollIntoView,
            userEvent: tr.annotation(Transaction.userEvent),
          };
        }),
        lineNumbers(),
        highlightActiveLineGutter(),
        highlightSpecialChars(),
        history(),
        foldGutter(),
        drawSelection(),
        indentOnInput(),
        bracketMatching(),
        rectangularSelection(),
        highlightActiveLine(),
        highlightSelectionMatches(),
        search({ top: true }),
        readOnlyCompartment.current.of([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]),
        keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
        language(lang),
        syntaxHighlighting(highlight),
        themeCompartment.current.of(editorTheme(darkRef.current, fontRef.current)),
        changesCompartment.current.of(changesAgainst(againstRef.current)),
        EditorView.lineWrapping,
        EditorView.updateListener.of((u) => {
          if (u.docChanged && !u.transactions.some((tr) => tr.annotation(External))) onChangeRef.current(u.state.sliceDoc());
        }),
      ],
    };
    const state = was ? EditorState.fromJSON(was.state, config, { history: historyField }) : EditorState.create({ doc: value, ...config });
    const v = new EditorView({ state, parent: host.current, scrollTo: was?.scroll });
    view.current = v;
    return () => {
      v.destroy();
      view.current = null;
    };
    // The editor is created once per document (and line separator); later value changes from outside are applied below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lang, separator]);

  // A layout effect: its cleanup runs while the editor is still on the page, so its scroll position can be read.
  useLayoutEffect(
    () => () => {
      const v = view.current;
      if (v) places.set(place, { text: v.state.sliceDoc(), state: v.state.toJSON({ history: historyField }), scroll: v.scrollSnapshot() });
    },
    [place],
  );

  // Text replaced from outside (reload, revert): swap the document without losing the editor, unless the new text
  // uses another line separator (then the editor is made again for it).
  useEffect(() => {
    const v = view.current;
    if (!v || v.state.sliceDoc() === value) return;
    const next = lineSeparatorOf(value);
    if (/[\r\n]/.test(value) && next !== separator) {
      setSeparator(next);
      return;
    }
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert: value },
      annotations: [External.of(true), Transaction.addToHistory.of(false)],
    });
  }, [value, separator]);

  // Only the theme extension is swapped: text, cursor, selection and undo history stay.
  useEffect(() => {
    view.current?.dispatch({ effects: themeCompartment.current.reconfigure(editorTheme(appTheme === "dark", codeFont)) });
  }, [appTheme, codeFont]);

  useEffect(() => {
    view.current?.dispatch({ effects: readOnlyCompartment.current.reconfigure([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]) });
  }, [readOnly]);

  // The changes shown follow the text they are told against: switched on or off, or a new text read after a save.
  useEffect(() => {
    view.current?.dispatch({ effects: changesCompartment.current.reconfigure(changesAgainst(against)) });
  }, [against]);

  return <div ref={host} className="h-full min-h-0 overflow-hidden" />;
}
