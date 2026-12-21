// Which tab a part of the page is drawn in, so that a key listener on the window acts only while that tab is the one in
// front. With two areas two editors are on screen, and each hears every key pressed in the window.
import { createContext, useContext } from "react";
import { useApp } from "../stores/app";
import { takesKeys } from "./panes";

/** The key of the tab a part of the page is drawn in; null outside the areas (a dialog, the sidebar). */
export const PaneTab = createContext<string | null>(null);

/** Asked by a key listener on the window before it acts: whether its tab is the one keys and commands go to. Outside
 *  the areas there is no other taker, so it is. */
export function useFront(): () => boolean {
  const key = useContext(PaneTab);
  return () => key === null || takesKeys(useApp.getState().activeTab, key);
}

/** A part of the tab in front, by selector. With two areas the document holds two editors, and the first match in the
 *  document may be the other one's: a menu would open at, and give the focus back to, the wrong table's button. */
export const inFront = <T extends Element = HTMLElement>(selector: string): T | null => document.querySelector<T>(`[data-front] ${selector}`) ?? document.querySelector<T>(selector);
