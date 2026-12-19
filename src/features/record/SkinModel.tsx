// A weapon skin's Model (Episode 8's newer client): not the item's own field, which the game does not read, but its
// DBWeaponSkinData row's, one model picker per faction that may use it (`weapon`: the Alliance of Light's, `weapon1`: the
// Union of Fury's), from the weapon type's own Item\NN.ITM. A model looked at is drawn on the stage at once; chosen, or
// typed and left with Enter or Tab, it is written to that table (useModelPick.ts `chooseSkin`).

import { useEffect, useRef, useState } from "react";
import { skinTyped, skinWhere, type ModelChoices, type SkinChoice } from "./modelPick.ts";
import { ModelPicker } from "./ModelPicker";
import type { ModelPick } from "./useModelPick";

export function SkinModel({ models, choices, skin, label }: { models: ModelPick; choices: ModelChoices; skin: SkinChoice; label: string }) {
  /** Text typed per column, until the row is read again. */
  const [typed, setTyped] = useState<Record<string, string>>({});
  /** The model last written per column, until the row is read again: Enter then leaving the box writes once. */
  const sent = useRef<Record<string, number>>({});
  useEffect(() => (setTyped({}), void (sent.current = {})), [skin]);
  const both = skin.sides.length > 1;
  const list = { ...choices, note: null };
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      {skin.entry !== null && skin.sides.map((side) => {
        const text = typed[side.column] ?? String(side.model);
        const choose = (model: number) => {
          sent.current[side.column] = model;
          setTyped((t) => ({ ...t, [side.column]: String(model) }));
          models.chooseSkin(side.column, model);
        };
        const commit = () => {
          const model = skinTyped(text, side.model);
          if (model !== null && sent.current[side.column] !== model) choose(model);
        };
        return (
          <div key={side.column} className="flex min-w-0 flex-col gap-0.5">
            {both && <span className="text-2xs text-text-2">{side.faction}</span>}
            <ModelPicker
              label={`${label}, ${side.faction}`} text={text} choices={list} reading={models.reading} changed={text !== String(side.model)}
              bad={text.trim() !== String(side.model) && skinTyped(text, side.model) === null}
              onType={(t) => (setTyped((old) => ({ ...old, [side.column]: t })), models.lookSkin(skinTyped(t, -1) || null, side.column))}
              onLook={(model) => models.lookSkin(model, side.column)} onChoose={choose} onOpen={models.open} onCommit={commit}
            />
          </div>
        );
      })}
      <span className="text-2xs leading-snug break-words text-text-2">{skinWhere(skin)}</span>
    </div>
  );
}
