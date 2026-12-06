import { createContext, useContext } from 'react';
import type { FestiveThemeMode, ResolvedFestiveTheme } from '@/lib/festiveThemes';

export type AppearanceMode = 'light' | 'dark' | 'system';

export interface ThemeContextValue {
  mode: AppearanceMode;
  resolvedTheme: 'light' | 'dark';
  setMode: (mode: AppearanceMode) => void;
  toggleTheme: () => void;
  festiveMode: FestiveThemeMode;
  resolvedFestive: ResolvedFestiveTheme;
  festiveMotion: boolean;
  setFestiveMode: (mode: FestiveThemeMode) => void;
  setFestiveMotion: (enabled: boolean) => void;
}

export const ThemeContext = createContext<ThemeContextValue>({
  mode: 'light',
  resolvedTheme: 'light',
  setMode: () => undefined,
  toggleTheme: () => undefined,
  festiveMode: 'none',
  resolvedFestive: 'none',
  festiveMotion: true,
  setFestiveMode: () => undefined,
  setFestiveMotion: () => undefined,
});

export function useAppearance(): ThemeContextValue {
  return useContext(ThemeContext);
}
