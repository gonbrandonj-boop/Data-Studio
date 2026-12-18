import { useEffect, useState } from "react";
import { api, errorMessage, type GameViewInfo } from "../lib/api";
import { Badge, KeyValue, Panel } from "../components/ui/primitives";

/** The 3D map view: drawn by the studio itself (Direct3D 11), and the graphics adapter it draws on. */
export function GameViewSettings() {
  const [info, setInfo] = useState<GameViewInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    api.gameViewInfo().then(
      (about) => live && (setInfo(about), setError(null)),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, []);

  return (
    <Panel title="Game view">
      <KeyValue
        rows={[
          ["View", "Built into the studio (Direct3D 11)"],
          ["Build", info?.build ? <Badge tone="ok">{info.build}</Badge> : "…"],
          ["Graphics adapter", info?.adapter ? `${info.adapter}${info.warp ? " (software)" : ""}` : "Known while the view runs"],
        ]}
      />
      {error && <p className="mt-2 text-2xs text-warn">{error}</p>}
    </Panel>
  );
}
