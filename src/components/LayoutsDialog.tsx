// Workspace layouts (Direction D v31): the five arrangements of one to four areas, Equalize, the layouts that come
// with the studio and the ones the user names. A layout is laid over what is open: no document is opened, closed,
// saved or changed by choosing one (components/layouts.ts).
import { Columns2, Equal, Grid2x2, LayoutPanelLeft, Rows2, Square, Trash2, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import type { CommandFound } from "../features/commands";
import { useApp } from "../stores/app";
import { detailsKindOf, isOpen } from "../features/drawer/rules";
import { PRESETS, SHAPES, detailsToKeep, layoutsFromKept, layoutsToKeep, nameWhy, shapeOf, tidyName, withLayout, withoutLayout, MOST_NAME, type NamedLayout } from "./layouts";
import { Modal } from "./Modal";
import { SHAPE_AREAS, type Shape } from "./panes";
import { Button, IconButton, TextInput, cx } from "./ui/primitives";

/** Where the named layouts are kept between runs. */
export const LAYOUTS_KEY = "studio.layouts";

const GLYPH: Record<Shape, LucideIcon> = { one: Square, columns: Columns2, rows: Rows2, three: LayoutPanelLeft, four: Grid2x2 };
/** Each arrangement is one of the studio's commands: the same one its menu line and Find run. */
const COMMAND: Record<Shape, string> = { one: "view.one", columns: "view.columns", rows: "view.rows", three: "view.three", four: "view.four" };

function kept(): NamedLayout[] {
  try {
    return layoutsFromKept(localStorage.getItem(LAYOUTS_KEY));
  } catch {
    return []; // storage switched off: none are kept
  }
}

const areasOf = (n: number): string => (n === 1 ? "1 area" : `${n} areas`);

export default function LayoutsDialog({ onClose }: { onClose: () => void }) {
  const layout = useApp((s) => s.layout);
  const tabs = useApp((s) => s.tabs);
  const activeTab = useApp((s) => s.activeTab);
  const narrow = useApp((s) => s.narrow);
  const drawer = useApp((s) => s.drawer);
  const [commands, setCommands] = useState<CommandFound[] | null>(null);
  const [named, setNamed] = useState<NamedLayout[]>(kept);
  const [name, setName] = useState("");
  const [note, setNote] = useState<{ text: string; warn: boolean } | null>(null);
  // What can run depends on what is open now: asked again whenever that changes.
  useEffect(() => {
    let live = true;
    void import("../features/commands").then(
      ({ commandsFound }) => live && setCommands(commandsFound("")),
      () => live && setNote({ text: "The commands could not be loaded. Close this window and open it again.", warn: true }),
    );
    return () => void (live = false);
  }, [layout, tabs, activeTab, narrow]);

  const now = shapeOf(layout);
  const say = (text: string | null, done: string) => setNote(text ? { text, warn: true } : { text: done, warn: false });
  const choose = (shape: Shape, label: string) => {
    if (shape === now) return;
    const command = commands?.find((c) => c.id === COMMAND[shape]);
    if (!command) return;
    if (command.off) return setNote({ text: `${label}: ${command.off}`, warn: true });
    void command.run();
    setNote({ text: `${label}: ${areasOf(SHAPE_AREAS[shape])}`, warn: false });
  };
  const apply = (l: NamedLayout) => say(useApp.getState().applyLayout(l), `${l.name} is laid over the open tabs`);
  const store = (next: NamedLayout[], done: string) => {
    try {
      localStorage.setItem(LAYOUTS_KEY, layoutsToKeep(next));
      setNamed(next);
      setNote({ text: done, warn: false });
    } catch {
      setNote({ text: "The layout was not kept: this window's storage is switched off or full", warn: true });
    }
  };
  const why = nameWhy(name, named);
  const save = () => {
    if (why) return setNote({ text: why, warn: true });
    const n = tidyName(name);
    // Details as it is for the document in front: shown or hidden, its tab, and where it stands.
    const kind = detailsKindOf(tabs.find((t) => t.key === activeTab));
    const details = detailsToKeep(kind ? isOpen(drawer, kind) : null, drawer.tab, useApp.getState().placing.place);
    const replaces = named.some((k) => k.name.toLowerCase() === n.toLowerCase());
    store(withLayout(named, { name: n, shape: now, split: layout.split, down: layout.down ?? 0.5, ...details }), replaces ? `${n} now keeps this arrangement` : `${n} is kept`);
    setName("");
  };

  return (
    <Modal title="Workspace layouts" onClose={onClose} width={610}>
      <div role="group" aria-label="Arrangement" className="grid grid-cols-5 gap-1.5">
        {SHAPES.map(({ shape, label, says }) => {
          const Icon = GLYPH[shape];
          const off = shape === now ? null : (commands?.find((c) => c.id === COMMAND[shape])?.off ?? null);
          return (
            <button key={shape} type="button" aria-pressed={shape === now} aria-disabled={off !== null || undefined} title={off ?? says} onClick={() => choose(shape, label)} className={cx("layout-tile", off !== null && "layout-tile-off")}>
              <Icon size={26} strokeWidth={1.5} aria-hidden />
              <span>{label}</span>
            </button>
          );
        })}
      </div>
      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
        <Button
          tone="ghost"
          icon={Equal}
          disabled={now === "one"}
          title={now === "one" ? "There is one area: nothing to make equal" : "Puts every divider in the middle"}
          onClick={() => {
            const s = useApp.getState();
            s.moveSplit(null);
            s.moveSplit(null, true);
            setNote({ text: "The areas are equal", warn: false });
          }}
        >
          Equalize areas
        </Button>
        <span className="mx-1 h-4 w-px bg-line" aria-hidden />
        <span className="text-2xs font-semibold text-text-2">Presets</span>
        {PRESETS.map((p) => (
          <Button key={p.name} title={p.says} onClick={() => apply(p)}>
            {p.name}
          </Button>
        ))}
      </div>
      <p role="status" className={cx("mt-2.5 min-h-[34px] text-xs", note?.warn ? "text-warn" : "text-text-2")} data-selectable>
        {note?.text ??
          (narrow && now !== "one"
            ? `The window is too narrow to show ${areasOf(SHAPE_AREAS[now])} now, so the tab in front has all of it. Make the window wider and the areas are back as they were.`
            : "A layout is laid over the tabs that are open. It opens and closes no document, and unsaved work stays where it is, in Review all.")}
      </p>
      <h3 className="mt-3 mb-1.5 text-sm font-semibold text-text-0">Named layouts</h3>
      <div className="flex gap-1.5">
        <TextInput
          aria-label="Name this layout"
          placeholder="Name this layout"
          value={name}
          maxLength={MOST_NAME}
          className="h-8! min-w-0 flex-1"
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            // A name being composed (an IME's candidate) is not saved by its Enter.
            if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
            e.preventDefault();
            save();
          }}
        />
        <Button tone="primary" className="h-8!" disabled={!tidyName(name)} title={why ?? `Keeps this arrangement: ${areasOf(SHAPE_AREAS[now])}, its dividers, whether Details shows and where it stands`} onClick={save}>
          Save layout
        </Button>
      </div>
      {named.length === 0 ? (
        <p className="mt-2 text-xs text-text-3">None yet. Arrange the window, name it and press Save layout.</p>
      ) : (
        <ul className="mt-2 flex flex-col" aria-label="Named layouts">
          {named.map((l) => {
            const Icon = GLYPH[l.shape];
            return (
              <li key={l.name} className="layout-row">
                <button type="button" title={`Lay ${l.name} over the open tabs`} onClick={() => apply(l)} className="flex min-w-0 flex-1 items-center gap-2 text-left">
                  <Icon size={15} strokeWidth={1.6} className="shrink-0 text-text-2" aria-hidden />
                  <span className="min-w-0 flex-1 truncate font-medium text-text-0">{l.name}</span>
                  <span className="tabular shrink-0 text-2xs text-text-2">{areasOf(SHAPE_AREAS[l.shape])}</span>
                </button>
                <IconButton icon={Trash2} label={`Remove the layout ${l.name}`} onClick={() => store(withoutLayout(named, l.name), `${l.name} is removed. The window stays as it is`)} />
              </li>
            );
          })}
        </ul>
      )}
      <p className="mt-3 text-2xs text-text-3">Kept on this computer with the studio's other choices: the areas, where the dividers stand, whether Details shows and where it stands. Reset layout, in the Workspace menu, is the way back to one area.</p>
    </Modal>
  );
}
