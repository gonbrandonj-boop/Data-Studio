// What's new, opened from Check for updates: one release's full changelog, over the whole window.
import { useEffect, useState } from "react";
import { ScrollText } from "lucide-react";
import { version } from "../../../package.json";
import { errorMessage } from "../../lib/api";
import { Button, EmptyState, Panel } from "../../components/ui/primitives";
import { SettingsPage } from "../../components/ui/SettingsPage";
import { checkUpdates, UPDATES_URL, type Release } from "./updates";

/** A line of the changelog: its `**short name**`, where it has one, stands out. */
function Line({ text }: { text: string }) {
  const [, name, rest] = /^\*\*(.+?)\*\*(.*)$/.exec(text) ?? [];
  return name ? (
    <>
      <strong className="font-semibold text-text-0">{name}</strong>
      {rest}
    </>
  ) : (
    text
  );
}

const Lines = ({ items }: { items: string[] }) => (
  <ul className="flex max-w-[80ch] list-disc flex-col gap-2 pl-4 text-sm leading-relaxed break-words text-text-1 marker:text-text-3">
    {items.map((text, i) => (
      <li key={i}>
        <Line text={text} />
      </li>
    ))}
  </ul>
);

export default function ChangelogPage() {
  const [releases, setReleases] = useState<Release[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [shown, setShown] = useState(0);
  const load = () => {
    setError(null);
    checkUpdates(UPDATES_URL).then(setReleases, (e: unknown) => setError(errorMessage(e)));
  };
  useEffect(load, []);

  if (error)
    return (
      <EmptyState icon={ScrollText} title="The changelog could not be read" action={<Button onClick={load}>Try again</Button>}>
        <p role="alert">{error}.</p>
      </EmptyState>
    );
  const release = releases?.[shown];
  if (!releases || !release) return (
      <div role="status" className="h-full">
        <EmptyState icon={ScrollText} title="Reading the changelog …" />
      </div>
    );
  return (
    <SettingsPage
      key={release.version}
      icon={ScrollText}
      title="What's new"
      subtitle={`Version ${release.version}, ${release.date}${release.version === version ? " (installed)" : ""}`}
      actions={
        releases.length > 1 && (
          <select className="h-8 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs" aria-label="Version" value={shown} onChange={(e) => setShown(Number(e.target.value))}>
            {releases.map((r, i) => (
              <option key={r.version} value={i}>
                Version {r.version}
              </option>
            ))}
          </select>
        )
      }
    >
      <Panel title="Highlights">
        <Lines items={release.notes} />
      </Panel>
      {release.changes?.map((s) => (
        <Panel key={s.title} title={s.title}>
          <Lines items={s.items} />
        </Panel>
      ))}
    </SettingsPage>
  );
}
