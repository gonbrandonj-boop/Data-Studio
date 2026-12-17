// A tab whose file Refresh found no more in its folder. It shows no other file and takes no edits; what was typed
// in it stays with the tab (closing it asks first), shown here to type again.
import { FileX2 } from "lucide-react";
import { EmptyState } from "../../components/ui/primitives";
import { opWords } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";
import { keptText } from "./follow";

export default function GoneFile({ tabKey }: { tabKey: string }) {
  const title = useApp((s) => s.tabs.find((t) => t.key === tabKey)?.title ?? "This file");
  const kept = keptText(useApp((s) => s.drafts[tabKey]), (op) => opWords(op));
  return (
    <EmptyState icon={FileX2} title={`${title} is not in the folder any more`}>
      <p>Refresh listed the folder again without this file: another program removed or renamed it. This tab shows no other file and takes no edits. Open the file again from the folder if it is there under another name.</p>
      {kept && (
        <>
          <p className="mt-3">What was typed in this tab and not saved, kept until the tab is closed:</p>
          <textarea readOnly aria-label="What was typed and not saved" className="mt-2 h-48 w-full max-w-3xl rounded border border-line bg-bg-1 p-2 text-left font-mono text-xs text-text-0" value={kept} />
        </>
      )}
    </EmptyState>
  );
}
