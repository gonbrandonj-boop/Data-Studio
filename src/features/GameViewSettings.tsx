import { useCallback, useEffect, useState } from "react";
import { api, errorMessage, type GameViewInfo } from "../lib/api";
import { useApp } from "../stores/app";
import { Badge, Button, KeyValue, Panel } from "../components/ui/primitives";
import { toolWords } from "./gameview/gameView";

/** The game view tool this studio starts (this PC's own setting) and what it says it is. */
export function GameViewSettings() {
  const toast = useApp((s) => s.toast);
  const [info, setInfo] = useState<GameViewInfo | null>(null);
  const [custom, setCustom] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const read = useCallback(async () => {
    try {
      const [prefs, about] = await Promise.all([api.prefsGet(), api.gameViewInfo()]);
      setCustom(!!prefs.viewTool);
      setInfo(about);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => void read(), [read]);

  const set = async (path: string | null) => {
    try {
      await api.prefsSetViewTool(path);
    } catch (e) {
      toast("error", errorMessage(e));
      return;
    }
    await read();
  };

  const words = info && toolWords(info, custom);
  return (
    <Panel title="Game view">
      <KeyValue
        rows={[
          ["View tool", words?.tool ?? "…"],
          [
            "Build",
            info?.build ? <Badge tone={info.build === "public" ? "ok" : "neutral"}>{info.build}</Badge> : "No tool answers",
          ],
          ["Graphics adapter", info?.adapter ? `${info.adapter}${info.warp ? " (software)" : ""}` : "Known while the tool runs"],
        ]}
      />
      <div className="mt-2 flex items-center gap-1.5">
        <Button
          onClick={async () => {
            const p = await api.pickFile("Select the view tool", ["exe"], "View tool");
            if (p) await set(p);
          }}
        >
          Choose…
        </Button>
        {custom && (
          <Button tone="ghost" onClick={() => void set(null)}>
            {words?.back ?? "Use the bundled tool"}
          </Button>
        )}
      </div>
      {words && <p className="mt-1 text-2xs text-text-3">{words.help}</p>}
      {error && <p className="mt-2 text-2xs text-warn">{error}</p>}
    </Panel>
  );
}
