// A tab on one file of an old client, in the text editor (the text kinds) or in hex (any file). The
// tab's key names the client, the file and the view (`legacyFileKey`).

import { FileQuestion } from "lucide-react";
import { EmptyState } from "../../components/ui/primitives";
import HexView from "./HexView";
import TextEditor from "./TextEditor";
import { parsePairKey } from "./pairs";
import { PairView } from "./route";
import { parseLegacyFileKey } from "./text";
import { useApp } from "../../stores/app";
import GoneFile from "./GoneFile";

export default function LegacyFile({ tabKey }: { tabKey: string }) {
  // Where Refresh moved the tab's file, or that it found it no more (an asset tab too: `followTabs`).
  const tab = useApp((s) => s.tabs.find((t) => t.key === tabKey));
  if (tab?.gone) return <GoneFile tabKey={tabKey} />;
  // The tab of a client's table and the linked server's copy, paired.
  const pair = parsePairKey(tabKey);
  if (pair) return <PairView tabKey={tabKey} archiveId={pair.archiveId} kind={pair.kind} />;
  const file = parseLegacyFileKey(tabKey);
  if (!file) return <EmptyState icon={FileQuestion} title="This tab names no file" />;
  const { archiveId, hex } = file;
  const at = tab?.entry === undefined ? file.at : { entry: tab.entry };
  // A file Refresh moved is read anew at its place now; what was typed stays with the tab (`drafts`).
  const shown = `${tab?.opened ?? 0}`;
  return hex ? <HexView key={shown} archiveId={archiveId} at={at} /> : <TextEditor key={shown} tabKey={tabKey} archiveId={archiveId} at={at} />;
}
