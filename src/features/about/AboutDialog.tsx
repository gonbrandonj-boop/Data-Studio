// About (sidebar): the studio's name, its version and who made it.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { version } from "../../../package.json";
import { buildWords, type Build } from "./build";
import { Button, KeyValue } from "../../components/ui/primitives";
import { Wordmark } from "../../components/Brand";
import dark from "../../assets/brand/strata-dark-680.webp";
import light from "../../assets/brand/strata-light-680.webp";
import { useTheme } from "../../lib/useTheme";
import { Modal } from "../../components/Modal";

export default function AboutDialog({ onClose }: { onClose: () => void }) {
  // The revision this build was made from, as the studio says it; the browser preview has none to say.
  const [build, setBuild] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    invoke<Build>("studio_build").then((b) => live && setBuild(buildWords(b)), () => undefined);
    return () => void (live = false);
  }, []);
  return (
    <Modal title="About" onClose={onClose} width={440} footer={<Button onClick={onClose}>Close</Button>}>
      <div className="flex flex-col gap-4">
        <Signature />
        <KeyValue
          rows={[
            ["Name", "Data Studio"],
            ["Version", version],
            ...(build ? [["Revision", build] as [string, string]] : []),
          ]}
        />
        <p className="border-t border-line pt-3 text-xs text-text-2">Developed by Velocity and Beno</p>
      </div>
    </Modal>
  );
}

function Signature() {
  const [theme] = useTheme();
  return (
    <div className="-mx-4 -mt-4 flex items-center justify-center gap-5 border-b border-line bg-[#0b0b0e] px-6 py-4 in-[.light]:bg-white">
      <img className="size-28" src={theme === "dark" ? dark : light} alt="" />
      <Wordmark className="w-[208px]" />
    </div>
  );
}
