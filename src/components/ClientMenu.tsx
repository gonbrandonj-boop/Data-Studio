// The menu of a client in the rail's Clients list: fold and unfold, its name, pin and place, its folder, and closing.
// What each item does is ClientList.tsx's; this lists what can run now. Loads with the table's menu, on first use.
import { ContextMenu } from "../features/table/ContextMenu";
import { TAG_LABEL, type Tag } from "./clientsRules";

export type ClientMenuAt = { identity: string; x: number; y: number; from: HTMLElement | null };
export type ClientAct = "fold" | "others" | "unfoldAll" | "foldAll" | "rename" | "group" | "tag" | "pin" | "up" | "down" | "reveal" | "copy" | "compare" | "auto" | "close" | "closeOthers";

export interface ClientMenuFacts {
  open: boolean;
  /** It has pages to fold. */
  pages: boolean;
  pinned: boolean;
  /** How many clients are open. */
  clients: number;
  /** It can go one place up, or down, among the clients it stands with. */
  up: boolean;
  down: boolean;
  /** "Automatically collapse inactive clients" is on. */
  auto: boolean;
  /** Its colour tag and its group, as the list keeps them (clientsRules.ts). */
  tag: Tag | null;
  group: string | null;
}

export default function ClientMenu({ at, name, facts, onAct, onClose }: { at: ClientMenuAt; name: string; facts: ClientMenuFacts; onAct: (act: ClientAct) => void; onClose: () => void }) {
  const several = facts.clients > 1;
  const items: { action: ClientAct; label: string; shortcut?: string }[] = [
    ...(facts.pages ? [{ action: "fold" as const, label: facts.open ? "Collapse" : "Expand", shortcut: facts.open ? "←" : "→" }] : []),
    ...(several ? [{ action: "others" as const, label: "Collapse others" }] : []),
    { action: "unfoldAll", label: "Expand all" },
    { action: "foldAll", label: "Collapse all" },
    { action: "rename", label: "Rename display name…", shortcut: "F2" },
    { action: "group", label: facts.group ? `Group: ${facts.group}…` : "Put in a group…" },
    { action: "tag", label: facts.tag ? `Colour tag: ${TAG_LABEL[facts.tag]}…` : "Colour tag…" },
    { action: "pin", label: facts.pinned ? "Unpin client" : "Pin client" },
    ...(facts.up ? [{ action: "up" as const, label: "Move up", shortcut: "Alt+↑" }] : []),
    ...(facts.down ? [{ action: "down" as const, label: "Move down", shortcut: "Alt+↓" }] : []),
    { action: "reveal", label: "Reveal in File Explorer" },
    { action: "copy", label: "Copy client path" },
    ...(facts.pages ? [{ action: "compare" as const, label: "Compare with another client…" }] : []),
    { action: "auto", label: "Automatically collapse inactive clients", shortcut: facts.auto ? "On" : "Off" },
    { action: "close", label: "Close client" },
    ...(several ? [{ action: "closeOthers" as const, label: "Close other clients" }] : []),
  ];
  const close = () => (onClose(), at.from?.isConnected && at.from.focus());
  return (
    <ContextMenu
      label={`Menu of ${name}`}
      x={at.x}
      y={at.y}
      items={items}
      absent={facts.pages ? [] : [{ label: "Compare with another client", reason: "This archive is no old client: it has no tables to compare" }]}
      onClose={close}
      onAction={(act) => {
        // Rename puts the keyboard in the name's own box: the row does not take the focus back.
        if (act === "rename" || act === "group" || act === "tag") onClose();
        else close();
        onAct(act);
      }}
    />
  );
}
