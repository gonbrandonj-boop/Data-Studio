// The window on one file of an open old client: the rows that name it (a row of a model list itself, and the
// items, monsters, NPCs and costumes whose model's row does), and, for a map, the records the map names. The lists
// are FileUses.tsx's, which a file's Properties show too.
import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { useFileAsk, type FileAsk } from "./ask";
import { FileUses } from "./FileUses";

function Window({ asked, close }: { asked: FileAsk; close: () => void }) {
  const [again, setAgain] = useState(0);
  const client = useApp((s) => s.archives[asked.archiveId]);
  if (!client) return null; // closed meanwhile
  return (
    <Modal
      title={`What names ${asked.name}`}
      width={760}
      onClose={close}
      footer={
        <>
          <Button tone="ghost" icon={RefreshCw} onClick={() => setAgain((x) => x + 1)} title="Reads the client's tables again if one changed, and asks again">Read again</Button>
          <Button onClick={close}>Close</Button>
        </>
      }
    >
      <FileUses asked={asked} again={again} close={close} className="min-h-[260px]" />
    </Modal>
  );
}

/** The window, when a file was asked about (the client's file list, Find's Alt+Enter on a file). */
export default function FileUsesLayer() {
  const asked = useFileAsk((s) => s.asked);
  if (!asked) return null;
  return <Window asked={asked} close={() => useFileAsk.setState({ asked: null })} />;
}
