// The game view's controls, under the map's tool row while Game is on: the light, the time of day, the
// season, snow, "As players see it" and [Save picture]. They change the game's picture only, never the world.

import { Camera } from "lucide-react";
import type { GameViewLook } from "../../lib/api";
import { Button, cx, Switch, WithReason } from "../../components/ui/primitives";
import { clock } from "../world/mapModel";

const LIGHTING = [["original", "Original"], ["modern", "Modern"], ["ultra", "Ultra"]] as const;
const SEASONS = [["none", "No season"], ["before", "Before the season"], ["active", "In season"], ["after", "After the season"]] as const;
/** Where the time starts when it is set. */
const NOON = 720;

/** The switch "Monsters and NPCs" (off at first) and what the page says of them. */
interface ActorsSwitch { on: boolean; setOn: (on: boolean) => void; words: readonly string[] }

/** `saveWhy`: why [Save picture] is greyed; null: it can save. `actors`: the monsters and NPCs' switch and words. */
export function GameViewBar({ look, onLook, onSave, saveWhy, actors }: { look: GameViewLook; onLook: (look: GameViewLook) => void; onSave: () => void; saveWhy: string | null; actors?: ActorsSwitch }) {
  const set = (change: Partial<GameViewLook>) => onLook({ ...look, ...change });
  return (
    <div role="group" aria-label="The game's picture" className="studio-hud flex max-h-[30vh] flex-wrap items-center gap-x-2 gap-y-1 overflow-y-auto rounded-md p-1.5">
      <div role="group" aria-label="Light" title="The sun, the sky's colour and the hours of the day are the studio's own in every light: an old client's map holds none of them. Original is the plainest" className="flex shrink-0 gap-0.5 rounded-sm border border-line bg-bg-1 p-0.5">
        {LIGHTING.map(([value, name]) => (
          <button key={value} type="button" aria-pressed={look.lighting === value} onClick={() => set({ lighting: value })} className={cx("h-7 rounded-xs px-2.5 text-xs font-medium", look.lighting === value ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}>
            {name}
          </button>
        ))}
      </div>
      <div className="flex items-center gap-1.5 text-xs">
          <Switch on={look.minute !== null} onChange={(on) => set({ minute: on ? NOON : null })} title="On: the light of the time the slider sets, in every light. Off: noon. The day is the studio's own: sunrise at 6:00, sunset at 18:00">
            Time
          </Switch>
          <input
            // Moving the slider turns Time on: a slider that moves and changes nothing reads as broken.
            type="range" min={0} max={1439} value={look.minute ?? NOON}
            onChange={(e) => set({ minute: Number(e.target.value) })} aria-label="Time of day" aria-valuetext={clock(look.minute ?? NOON)} className={cx("w-24", look.minute === null && "opacity-60")}
          />
          <span className="w-12 font-mono tabular">{clock(look.minute ?? NOON)}</span>
        </div>
      <select
        aria-label="Season" title="The studio's own picture of a season: frost before and after it, snow in it, on the ground that faces up. No old client's files hold seasons, and how the game shows one was not found" value={look.season} onChange={(e) => set({ season: e.target.value as GameViewLook["season"] })}
        className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none"
      >
        {SEASONS.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
      </select>
      <Switch on={look.snow} onChange={(snow) => set({ snow })} title="The snow theme: the studio's own white cover on the ground that faces up, and a colder light">Snow</Switch>
      <Switch on={look.as_players} onChange={(as_players) => set({ as_players })} title="The players' view distance and fade, from the point the camera looks at; off: the whole map">
        As players see it
      </Switch>
      {actors && (
        <Switch on={actors.on} onChange={actors.setOn} title="The server map's monsters and NPCs, where the server would place them; off: none">
          Monsters and NPCs
        </Switch>
      )}
      <WithReason reason={saveWhy}>
        <Button icon={Camera} disabled={saveWhy !== null} onClick={onSave}>Save picture</Button>
      </WithReason>
      {actors?.on && actors.words.length > 0 && (
        <p role="status" className="w-full max-w-xl px-1 text-xs text-text-1" data-selectable>
          {actors.words.join(" ")}
        </p>
      )}
    </div>
  );
}
