// The drawn mark of a client's folder or file, as Direction D v31 draws them: a folder with its family's face and a
// sign for what it holds, a sheet with a turned corner for a file. Which family and which sign is familyRules.ts; the
// marks are drawings, the same in both themes, and say nothing a name beside them does not say (aria-hidden).

import { useId } from "react";
import {
  Archive, AudioLines, Box, Clapperboard, Coins, File, FileCog, FileText, FolderOpen, Image, Layers, Map as MapIcon,
  MessageSquareText, Monitor, Package, PanelsTopLeft, PawPrint, ScrollText, Shield, Sparkles, Sword, Swords, Table2,
  UserRound, Users, Wind, Zap, type LucideIcon,
} from "lucide-react";
import { FAMILY_TONES, type Family, type FolderSign, type SheetSign } from "./familyRules";

const FOLDER_ICON: Record<FolderSign, LucideIcon> = {
  data: Package, client: Monitor, item: Swords, monster: PawPrint, character: UserRound, interface: PanelsTopLeft,
  map: MapIcon, model: Box, image: Image, texture: Layers, sound: AudioLines, effect: Sparkles, ambient: Wind, skill: Zap,
  weapon: Sword, quest: ScrollText, guild: Shield, npc: Users, table: Table2, motion: Clapperboard, folder: FolderOpen,
};
const SHEET_ICON: Record<SheetSign, LucideIcon> = {
  item: Swords, monster: PawPrint, cash: Coins, character: UserRound, skill: Zap, npcquest: MessageSquareText, npc: Users,
  quest: ScrollText, enchant: Sparkles, table: Table2, text: FileText, model: Box, motion: Clapperboard, effect: Sparkles,
  map: MapIcon, image: Image, sound: AudioLines, config: FileCog, archive: Archive, file: File,
};
/** The ink of a sign on a mark's face: dark on every family's light face. */
const INK = "#11233c";

export function FolderMark({ family, sign, className }: { family: Family; sign: FolderSign; className?: string }) {
  const uid = `f${useId().replace(/[^a-z0-9]/gi, "")}`;
  const [pale, tint, deep] = FAMILY_TONES[family];
  const Icon = FOLDER_ICON[sign];
  return (
    <svg viewBox="0 0 100 80" aria-hidden="true" fill="none" className={className} data-family={family}>
      <defs>
        <linearGradient id={uid} x1=".32" y1="0" x2=".74" y2=".96">
          <stop stopColor={pale} /><stop offset=".25" stopColor={tint} /><stop offset="1" stopColor={deep} />
        </linearGradient>
      </defs>
      <path d="M9 22Q9 15 15 15H38L46 22H84Q90 22 90 28V64Q90 69 84 69H16Q9 69 9 63Z" fill={deep} stroke={tint} strokeWidth="1.2" />
      <rect x="17" y="24" width="64" height="32" rx="3" fill={pale} />
      <path d="M7 35Q6 30 13 30H87Q94 30 93 35L89 65Q88 70 83 70H17Q12 70 11 65Z" fill={`url(#${uid})`} stroke={pale} strokeWidth=".85" />
      <Icon x={37} y={37} width={26} height={26} color={INK} opacity={0.86} strokeWidth={1.75} />
    </svg>
  );
}

export function SheetMark({ family, sign, className }: { family: Family; sign: SheetSign; className?: string }) {
  const uid = `s${useId().replace(/[^a-z0-9]/gi, "")}`;
  const [pale, tint, deep] = FAMILY_TONES[family];
  const Icon = SHEET_ICON[sign];
  return (
    <svg viewBox="0 0 100 80" aria-hidden="true" fill="none" className={className} data-family={family}>
      <defs>
        <linearGradient id={uid} x1=".32" y1="0" x2=".74" y2=".96">
          <stop stopColor={pale} /><stop offset=".25" stopColor={tint} /><stop offset="1" stopColor={deep} />
        </linearGradient>
      </defs>
      <path d="M27 12H59L73 26V71H27Z" fill={deep} opacity=".8" />
      <path d="M26 7H58L74 23V65Q74 69 70 69H26Q22 69 22 65V11Q22 7 26 7Z" fill={`url(#${uid})`} stroke={pale} strokeWidth="1.15" />
      <path d="M58 7L74 23H61Q58 23 58 20Z" fill="#fff" opacity=".78" />
      <Icon x={37} y={25} width={24} height={24} color={INK} strokeWidth={1.75} />
      <path d="M31 56H65M31 61H50" opacity=".6" stroke={INK} strokeWidth="2" />
    </svg>
  );
}
