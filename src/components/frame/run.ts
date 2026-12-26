// One of the studio's commands, run by its id from a button of the frame or of Home, as its menu line runs it.
import { useApp } from "../../stores/app";

/** Runs the command: it is asked again whether it can run, and says why when it cannot (features/commands.ts). */
export async function runCommand(id: string): Promise<void> {
  try {
    const { commandsFound } = await import("../../features/commands");
    await commandsFound("").find((c) => c.id === id)?.run();
  } catch {
    useApp.getState().toast("error", "The command did not start: its code did not load. Try again");
  }
}
