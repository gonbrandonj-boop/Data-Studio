// "This PC runs the live game" (Prefs.liveGamePc), as last read or set, for the status line. Whoever reads or sets the
// preference notes it here; the preference itself stays where it is kept.
import { create } from "zustand";

/** `live`: undefined while it has not been read, null when it could not be read. */
export const useLiveGuard = create<{ live: boolean | null | undefined }>(() => ({ live: undefined }));
export const noteLiveGuard = (live: boolean | null): void => useLiveGuard.setState({ live });
