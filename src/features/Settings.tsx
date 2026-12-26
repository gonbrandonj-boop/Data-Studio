import { lazy, Suspense, useEffect, useState } from "react";
import {
  api,
  errorMessage,
  type ProjectView,
} from "../lib/api";
import { CODE_FONTS, CODE_SIZES, setCodeFont, useCodeFont } from "../lib/codeFont";
import type { Theme } from "../lib/theme.ts";
import { useMotion } from "../lib/useMotion.ts";
import { useTheme } from "../lib/useTheme.ts";
import { OpenFromWindows } from "./legacy/OpenFromWindows";
import { SahKeys } from "./legacy/SahKeys";
import { useApp } from "../stores/app";
import { Button, cx, KeyValue, Panel, Switch, WithReason } from "../components/ui/primitives";
import { SettingsPage } from "../components/ui/SettingsPage";
import { GameViewSettings } from "./GameViewSettings";
import { HistoryMemorySetting } from "./servermap/HistoryMemorySetting";

const CodePages = lazy(() => import("./table/CodePages"));

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none";

/** An old client's project: its client and work folder, and the episode and code page it is read
 *  with. Each choice is saved at once. */
function OldClient({ project }: { project: ProjectView }) {
  const [pages, setPages] = useState<[string, string][]>([]);
  const [suggest, setSuggest] = useState(false);
  useEffect(() => {
    void api.projectCodePages().then(setPages, () => setPages([]));
  }, []);
  const run = async (change: () => Promise<ProjectView | null>) => {
    try {
      const view = await change();
      if (view && useApp.getState().project?.dir === view.dir) useApp.getState().setProject(view);
    } catch (e) {
      useApp.getState().toast("error", errorMessage(e));
    }
  };
  const setPage = (label: string) =>
    run(async () => {
      const { codePage, changed, kept } = await api.tableSetCodePage(label);
      useApp.getState().setCodePageAll(codePage, changed, "project");
      if (kept) useApp.getState().toast("warn", kept);
      return api.projectCurrent();
    });
  const page = project.manifest.textCodePage ?? "windows-1252";
  return (
    <Panel title="Old client">
      <p className="pb-2 text-2xs text-text-3">
        This project stores the client&rsquo;s changes and settings. It can open without a project key.
      </p>
      <KeyValue rows={[["Client", project.manifest.archives[0] ?? project.manifest.clientRoot], ["Work folder", project.dir]]} />
      <div className="grid grid-cols-[150px_1fr] items-center gap-3 border-b border-line py-2">
        <label htmlFor="old-client-episode" className="text-sm text-text-1">Episode</label>
        <select id="old-client-episode" className={cx(SELECT, "w-fit")} value={project.episode ?? ""} onChange={(e) => void run(() => api.projectSetEpisode(e.target.value ? Number(e.target.value) : null))}>
          <option value="">Not set</option>
          {[4, 5, 6, 8].map((n) => (
            <option key={n} value={n}>
              Episode {n}
            </option>
          ))}
        </select>
      </div>
      <div className="grid grid-cols-[150px_auto_1fr] items-center gap-3 py-2">
        <label htmlFor="old-client-page" className="text-sm text-text-1">Code page</label>
        <select id="old-client-page" className={cx(SELECT, "w-fit")} value={page} onChange={(e) => void setPage(e.target.value)}>
          {(pages.some(([label]) => label === page) ? pages : [[page, page] as [string, string], ...pages]).map(([label, name]) => (
            <option key={label} value={label}>
              {name}
            </option>
          ))}
        </select>
        <Button className="w-fit" title="Which code page the texts of each open table fit, and change several tables at once" onClick={() => setSuggest(true)}>Code pages of open tables…</Button>
      </div>
      <p className="text-2xs text-text-3">The episode is kept with the project; a build still asks which episode to make. The code page is the one this project&rsquo;s clients are read and written in, unless a client has a page of its own (Code pages of open tables). With none chosen here either, each table opens in the page its texts tell.</p>
      {suggest && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Code pages of open tables" />}>
          <CodePages onClose={() => setSuggest(false)} />
        </Suspense>
      )}
    </Panel>
  );
}

const THEMES: { theme: Theme; label: string }[] = [{ theme: "dark", label: "Dark" }, { theme: "light", label: "Light" }];

/** How the studio looks, at the top of the page: the theme and less motion, each kept at once on this PC. The theme
 *  is also the left rail's button and the command "Switch between light and dark". */
function Look() {
  const [theme, setTheme] = useTheme();
  const [motion, setMotion] = useMotion();
  return (
    <Panel title="Look">
      <div className="grid grid-cols-[150px_1fr] items-center gap-x-3 gap-y-2">
        <span id="look-theme" className="text-sm text-text-1">Theme</span>
        <div role="radiogroup" aria-labelledby="look-theme" className="flex gap-1"
          onKeyDown={(e) => {
            // One stop for the group, the arrow keys choose: as a group of radio buttons does.
            if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) return;
            e.preventDefault();
            const next = theme === "dark" ? "light" : "dark";
            setTheme(next);
            e.currentTarget.querySelector<HTMLElement>(`[data-theme="${next}"]`)?.focus();
          }}>
          {THEMES.map((t) => (
            <button key={t.theme} type="button" role="radio" data-theme={t.theme} aria-checked={theme === t.theme} tabIndex={theme === t.theme ? 0 : -1} onClick={() => setTheme(t.theme)}
              className={cx("h-7 rounded-sm border px-3 text-sm font-medium", theme === t.theme ? "border-gold bg-bg-4 text-text-0" : "border-line-strong bg-bg-2 text-text-1 hover:bg-bg-3")}>
              {t.label}
            </button>
          ))}
        </div>
        <span className="text-sm text-text-1">Motion</span>
        <div className="flex items-center gap-3">
          <Switch on={motion === "less"} onChange={(on) => setMotion(on ? "less" : "system")}>
            Less motion
          </Switch>
          <span className="text-2xs text-text-3">Nothing slides or fades, and a 3D preview stands still until you turn it. Also so when Windows is set to show fewer animations.</span>
        </div>
      </div>
    </Panel>
  );
}

/** The text editor's font and size, kept at once. */
function TextEditorFont() {
  const { font, size } = useCodeFont();
  return (
    <div className="flex flex-wrap items-center gap-3">
      <label className="flex items-center gap-2 text-sm text-text-1">
        Font
        <select className={SELECT} value={font} onChange={(e) => setCodeFont({ font: e.target.value })}>
          <option value="">Studio font</option>
          {CODE_FONTS.map((f) => (
            <option key={f}>{f}</option>
          ))}
        </select>
      </label>
      <label className="flex items-center gap-2 text-sm text-text-1">
        Size
        <select className={SELECT} value={size} onChange={(e) => setCodeFont({ size: Number(e.target.value) })}>
          {CODE_SIZES.map((s) => (
            <option key={s} value={s}>
              {s} px
            </option>
          ))}
        </select>
      </label>
      <span className="text-2xs text-text-3">For text files. Tables keep their own look.</span>
    </div>
  );
}





/** The studio's settings. The page opens with or without a project (the owner, 2026-12-20): only "Old client" is a
 *  project's own, and is shown with one. */
export function Settings() {
  const project = useApp((s) => s.project);
  const autoSave = useApp((s) => s.autoSave);
  const autoSaveLocked = useApp((s) => s.autoSaveLocked);
  const setAutoSave = useApp((s) => s.setAutoSave);
  return (
    <SettingsPage title="Settings" subtitle={project ? project.manifest.name : "The studio's own, kept on this PC"}>
        <Look />

        {project && <OldClient project={project} />}

        <Panel title="Table editor">
          <div className="flex items-center gap-3">
            <WithReason reason={autoSaveLocked}>
              <Switch on={autoSave} onChange={(on) => void setAutoSave(on)} disabled={autoSaveLocked !== null}>
                Auto-save
              </Switch>
            </WithReason>
            <span className="text-2xs text-text-3">
              Saves a table 2 seconds after your last edit, and when you close it or switch tabs. A table with problems is never saved.
            </span>
          </div>
          {autoSaveLocked && <p className="mt-2 text-2xs text-warn">{autoSaveLocked}</p>}
        </Panel>

        <Panel title="Text editor">
          <TextEditorFont />
        </Panel>

        <Panel title="Undo after a save">
          <HistoryMemorySetting />
        </Panel>

        {/* Also on Home. */}
        <Panel title="Open from Windows">
          <OpenFromWindows />
        </Panel>

        <Panel title="Keys">
          <SahKeys />
        </Panel>

        <GameViewSettings />
    </SettingsPage>
  );
}
