// What a window over an open record form calls before it opens something elsewhere (giveWay.ts), with the refusal
// said as a toast.
import { useApp } from "../../stores/app";
import { formsGiveWay } from "./giveWay.ts";

/** True when no form is left in the way: the caller goes on. False: a form holds values not applied, and it was said. */
export const leaveForms = (): boolean => formsGiveWay((why) => useApp.getState().toast("warn", why));
