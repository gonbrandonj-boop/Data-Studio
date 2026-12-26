// The design system on one page (docs/REDESIGN.md, task B8): every token and every shared part, in the theme that is
// on, each in the states it has. Hover, pressed and the keyboard's ring are the live ones: point at a part, or Tab to
// it. What the tracker lists and the studio does not have yet is named at the end, not drawn as if it were there.
import { useEffect, useState, type ReactNode } from "react";
import { Database, FolderOpen, Pencil, Save, Search, Trash2 } from "lucide-react";
import { Modal } from "../../components/Modal";
import { Banner } from "../../components/ui/Banner";
import { Badge, Button, cx, EmptyState, Field, IconButton, KeyValue, Switch, TextInput, WithReason } from "../../components/ui/primitives";
import { useTheme } from "../../lib/useTheme";
import { MISSING, SHAPES, SIZES, STATES, SURFACES, TEXTS, ACCENTS, LINES } from "./tokens";

/** A token's value as the page has it now, so the sample is of the theme that is on and never of a copy. */
function useToken(name: string, theme: string): string {
  const [value, setValue] = useState("");
  useEffect(() => setValue(getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim()), [name, theme]);
  return value;
}

function Section({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <section className="border-t border-line py-4 first:border-t-0">
      <h2 className="text-sm font-semibold text-text-0">{title}</h2>
      {note && <p className="mt-0.5 max-w-[86ch] text-xs text-text-2">{note}</p>}
      <div className="mt-3 flex flex-wrap items-start gap-x-6 gap-y-3">{children}</div>
    </section>
  );
}

function Swatch({ token, use, theme, on }: { token: string; use: string; theme: string; on?: string }) {
  const value = useToken(token, theme);
  return (
    <div className="w-[168px]">
      <div className="flex h-10 items-center justify-center rounded-sm border border-line-strong text-xs" style={{ background: on ? `var(--${on})` : `var(--${token})`, color: on ? `var(--${token})` : undefined }}>
        {on && "Aa 0123"}
      </div>
      <div className="mt-1 truncate font-mono text-2xs text-text-1" title={`--${token}`}>{token}</div>
      <div className="flex justify-between gap-2 text-2xs text-text-2">
        <span className="truncate">{use}</span>
        <span className="shrink-0 font-mono tabular">{value}</span>
      </div>
    </div>
  );
}

function Sample({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col items-start gap-1">
      {children}
      <span className="text-2xs text-text-3">{label}</span>
    </div>
  );
}

export default function DesignSample() {
  const [theme, setTheme] = useTheme();
  const [on, setOn] = useState(true);
  const [dialog, setDialog] = useState(false);
  const [typed, setTyped] = useState("Long Sword");
  return (
    <div className="h-full overflow-y-auto bg-bg-0">
      <div className="mx-auto max-w-[1180px] px-6 py-4">
        <header className="flex items-center gap-3 pb-3">
          <div className="min-w-0 flex-1">
            <h1 className="text-lg font-semibold tracking-tight text-text-0">Design sample</h1>
            <p className="text-xs text-text-2">The studio's colours, type, shapes and shared parts, as they are drawn now in the {theme} theme.</p>
          </div>
          <Button onClick={() => setTheme(theme === "light" ? "dark" : "light")}>Show in {theme === "light" ? "dark" : "light"}</Button>
        </header>

        <Section title="Surfaces" note="Five steps and a hairline. The window's canvas is the darkest; a panel lies one step up, a raised part one more. A field is a well, darker than its panel.">
          {SURFACES.map((s) => <Swatch key={s.token} theme={theme} {...s} />)}
        </Section>
        <Section title="Lines" note="A hairline between parts, a stronger line around a control, and the edge of a field, which is 3 to 1 on every surface.">
          {LINES.map((s) => <Swatch key={s.token} theme={theme} {...s} />)}
        </Section>
        <Section title="Text" note="Four strengths, each 4.5 to 1 or more on every surface (tests/ui/theme.test.ts measures them).">
          {TEXTS.map((s) => <Swatch key={s.token} theme={theme} {...s} on="color-bg-0" />)}
        </Section>
        <Section title="The accent" note="Blue means the main action here, what is chosen, and where the keyboard is. The label on a blue fill is deep navy in the dark theme and white in the light one.">
          {ACCENTS.map((s) => <Swatch key={s.token} theme={theme} {...s} />)}
        </Section>
        <Section title="States" note="Never by colour alone: each has its mark and its word beside it.">
          {STATES.map((s) => <Swatch key={s.token} theme={theme} {...s} on="color-bg-0" />)}
        </Section>

        <Section title="Type" note="One face for words, one for numbers, file names and code. Nothing is smaller than 12.">
          <div className="flex flex-col gap-1.5">
            {SIZES.map((s) => (
              <div key={s.name} className="flex items-baseline gap-4">
                <span className="w-44 shrink-0 text-2xs text-text-3">{s.name} · {s.px}</span>
                <span className={cx(s.className, "text-text-0")}>{s.sample}</span>
              </div>
            ))}
            <div className="flex items-baseline gap-4">
              <span className="w-44 shrink-0 text-2xs text-text-3">Numbers in a column</span>
              <span className="font-mono text-sm text-text-0 tabular">1,001 · 16,949 · 0.25 · -32,768</span>
            </div>
          </div>
        </Section>
        <Section title="Shape" note="A field's and a chip's corner (4), a button's and a row's (5), a panel's and a tab's (6). What floats is rounder: a menu 9, a window 11.">
          {SHAPES.map((s) => (
            <Sample key={s.token} label={`${s.use} · ${s.token}`}>
              <div className="h-10 w-24 border border-line-strong bg-bg-2" style={{ borderRadius: `var(--${s.token})` }} />
            </Sample>
          ))}
        </Section>

        <Section title="Buttons" note="One main button to a view: in the window that is Review all in the title line, in a dialog its own. A document's own save is the tinted one. Off, a button says why when pointed at.">
          <Sample label="Main"><Button tone="primary" icon={Save}>Save the 2 ticked</Button></Sample>
          <Sample label="Tinted"><Button tone="tinted" icon={Save}>Save to change list</Button></Sample>
          <Sample label="Ordinary"><Button icon={FolderOpen}>Choose…</Button></Sample>
          <Sample label="Quiet"><Button tone="ghost">Format</Button></Sample>
          <Sample label="Danger"><Button tone="danger" icon={Trash2}>Remove…</Button></Sample>
          <Sample label="Main, off"><WithReason reason="Nothing is ticked"><Button tone="primary" icon={Save} disabled>Nothing to save</Button></WithReason></Sample>
          <Sample label="Tinted, off"><WithReason reason="No edits to save"><Button tone="tinted" icon={Save} disabled>Save to change list</Button></WithReason></Sample>
          <Sample label="Ordinary, off"><WithReason reason="No server folder is linked"><Button disabled>Unlink</Button></WithReason></Sample>
          <Sample label="Icon only, named"><IconButton icon={Pencil} label="Rename" onClick={() => {}} /></Sample>
          <Sample label="Icon only, off"><IconButton icon={Pencil} label="Rename: nothing is chosen" disabled onClick={() => {}} /></Sample>
        </Section>
        <Section title="Fields">
          <Sample label="Text"><TextInput aria-label="Sample text" value={typed} onChange={(e) => setTyped(e.target.value)} /></Sample>
          <Sample label="Empty, with a hint"><TextInput aria-label="Sample filter" placeholder="Filter by name or path" /></Sample>
          <Sample label="Off"><TextInput aria-label="Sample off" value="Read only" disabled readOnly /></Sample>
          <Sample label="A number">
            <TextInput aria-label="Sample number" className="w-24 text-right font-mono tabular" defaultValue="256" inputMode="numeric" />
          </Sample>
          <Sample label="A choice">
            <select aria-label="Sample choice" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0" defaultValue="all">
              <option value="all">Names: all</option>
              <option value="named">Named only</option>
            </select>
          </Sample>
          <Sample label="Switch"><Switch on={on} onChange={setOn}>Auto-save</Switch></Sample>
          <Sample label="Switch, off"><Switch on={false} onChange={() => {}} disabled>Writing</Switch></Sample>
          <Sample label="Labelled, with a hint">
            <Field label="History memory" hint="0 to 16384; 0 keeps no save."><TextInput className="w-24 text-right font-mono" defaultValue="256" /></Field>
          </Sample>
        </Section>
        <Section title="Marks and notices">
          {(["neutral", "gold", "ok", "warn", "err", "info"] as const).map((tone) => (
            <Sample key={tone} label={`Badge, ${tone === "gold" ? "accent" : tone}`}><Badge tone={tone}>{tone === "ok" ? "Saved" : tone === "warn" ? "2 unsaved" : tone === "err" ? "Refused" : tone === "info" ? "Changed" : tone === "gold" ? "Chosen" : "Episode 5"}</Badge></Sample>
          ))}
          <div className="grid w-full grid-cols-2 gap-2">
            <Banner tone="ok" title="Read again after the save">Every place holds what was saved.</Banner>
            <Banner tone="info" title="Not connected">The client can be saved without the database.</Banner>
            <Banner tone="warn" title="Changed meanwhile">The value was changed in the database since it was read. Compare again.</Banner>
            <Banner tone="err" title="Nothing was sent">The row is not in the table any more.</Banner>
          </div>
        </Section>
        <Section title="A row, a list, a pair" note="One line a thing: its name, then what the name is of, then what it measures.">
          <ul className="w-[420px] overflow-hidden rounded-sm border border-line">
            {[["Items", "Item\\Item.SData", false], ["Monsters", "Monster\\Monster.SData", true], ["Skills", "Character\\Skill.SData", false]].map(([name, file, chosen]) => (
              <li key={name as string} className="border-b border-line last:border-b-0">
                <button type="button" aria-current={chosen ? "true" : undefined} className={cx("flex h-7 w-full items-center gap-2.5 px-2.5 text-left hover:bg-bg-3", chosen && "bg-bg-4")}>
                  <Database size={14} className={chosen ? "text-gold" : "text-text-3"} />
                  <span className="text-sm font-medium text-text-0">{name}</span>
                  <span className="min-w-0 flex-1 truncate font-mono text-2xs text-text-2">{file}</span>
                </button>
              </li>
            ))}
          </ul>
          <div className="w-[320px]"><KeyValue rows={[["Format profile", "Episodes 4 to 6"], ["What its tables say", "Episode 5"], ["Files", "24,633"]]} /></div>
        </Section>
        <Section title="A whole view: empty, reading, failed" note="Empty says what the page is for and holds the one step that fills it. Reading says what is read. Failed says what was kept and what to do.">
          <div className="h-56 w-[360px] rounded-sm border border-line">
            <EmptyState icon={Search} title="No database connections" action={<Button tone="primary">Add…</Button>}>Open a copy of PS_GameDefs. It opens read only.</EmptyState>
          </div>
          <div className="flex h-56 w-[260px] items-center justify-center rounded-sm border border-line text-xs text-text-2" role="status">Reading the client's tables…</div>
          <div className="w-[360px]"><Banner tone="err" title="The client's setup could not be read">The file is in use by another program. Your edits are kept. Close the other program, then choose Read again.</Banner></div>
        </Section>
        <Section title="A window over the page" note="Tab stays inside it, Escape closes the one in front, and the keyboard returns to what opened it.">
          <Button onClick={() => setDialog(true)}>Open a sample window</Button>
        </Section>
        <Section title="Not built yet" note="Parts the redesign names and the studio does not have as shared parts. Each is a task in docs/REDESIGN.md (B9, B10); none is drawn here as if it existed.">
          <ul className="grid w-full grid-cols-2 gap-x-8 gap-y-1 text-xs text-text-1">
            {MISSING.map((m) => <li key={m} className="flex gap-2"><span className="text-text-3">·</span>{m}</li>)}
          </ul>
        </Section>
      </div>
      {dialog && (
        <Modal title="A sample window" onClose={() => setDialog(false)} width={420}
          footer={<><Button tone="ghost" onClick={() => setDialog(false)}>Cancel</Button><Button tone="primary" onClick={() => setDialog(false)}>Done</Button></>}>
          <Field label="A field to Tab through"><TextInput defaultValue="Tab goes round this window" /></Field>
        </Modal>
      )}
    </div>
  );
}
