import { atom, useAtomValue, useSetAtom } from "jotai";

import {
  THEMES,
  getPreferredTheme,
  setTheme,
  themeMediaQuery,
  type Theme,
} from "@/features/theme";
import { atomWithStorage } from "jotai/utils";
import { useEffect } from "react";

// theme

export type ThemeOption = Theme | "Automatic";

const _automaticThemeAtom = atom<Theme>(getPreferredTheme());
export const themeOptionAtom = atomWithStorage<ThemeOption>(
  "theme",
  "Automatic",
);

/**
 * Anything that is not a known theme (stored "Automatic", or junk like a raw "System" written by an
 * older build or another tool) resolves to the system theme, so every consumer gets a real Theme.
 */
export const resolveTheme = (option: unknown, automatic: Theme): Theme =>
  (THEMES as readonly unknown[]).includes(option) ? (option as Theme) : automatic;

export const themeAtom = atom((get) =>
  resolveTheme(get(themeOptionAtom), get(_automaticThemeAtom)),
);

/**
 * Should be called everytime users preferred theme changes.
 * This will try to update the application theme if it is Automatic.
 */
const tryUpdateThemeIfAutomaticAtom = atom(null, (_, set) => {
  set(_automaticThemeAtom, getPreferredTheme());
});

// other stuff
export const editorFontSizeAtom = atomWithStorage("editorFontSize", 12);

// hooks
export const useAutomaticTheme = () => {
  const tryUpdateThemeIfAutomatic = useSetAtom(tryUpdateThemeIfAutomaticAtom);
  const theme = useAtomValue(themeAtom);

  useEffect(() => {
    const handleChange = () => {
      tryUpdateThemeIfAutomatic();
    };

    themeMediaQuery.addEventListener("change", handleChange);

    handleChange();

    return () => themeMediaQuery.removeEventListener("change", handleChange);
  }, [tryUpdateThemeIfAutomatic]);

  useEffect(() => {
    setTheme(theme);
  }, [theme]);
};
