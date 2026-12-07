import { createContext, useContext } from 'react';
import type { FestiveThemeMode, ResolvedFestiveTheme } from '@/lib/festiveThemes';

export type AppearanceMode = 'light' | 'dark' | 'system';

export interface FestiveThemeController {
  canManage: boolean;
  saving: boolean;
  update: (mode: FestiveThemeMode, motion: boolean) => Promise<void>;
}

export interface ThemeContextValue {
  mode: AppearanceMode;
  resolvedTheme: 'light' | 'dark';
  setMode: (mode: AppearanceMode) => void;
  toggleTheme: () => void;
  festiveMode: FestiveThemeMode;
  resolvedFestive: ResolvedFestiveTheme;
  festiveMotion: boolean;
  canManageFestiveTheme: boolean;
  festiveSaving: boolean;
  setFestiveMode: (mode: FestiveThemeMode) => void;
  setFestiveMotion: (enabled: boolean) => void;
  syncServerFestiveTheme: (mode: FestiveThemeMode, motion: boolean) => void;
  setFestiveController: (controller: FestiveThemeController | null) => void;
}

export const ThemeContext = createContext<ThemeContextValue>({
  mode: 'light',
  resolvedTheme: 'light',
  setMode: () => undefined,
  toggleTheme: () => undefined,
  festiveMode: 'none',
  resolvedFestive: 'none',
  festiveMotion: true,
  canManageFestiveTheme: false,
  festiveSaving: false,
  setFestiveMode: () => undefined,
  setFestiveMotion: () => undefined,
  syncServerFestiveTheme: () => undefined,
  setFestiveController: () => undefined,
});

export function useAppearance(): ThemeContextValue {
  return useContext(ThemeContext);
}
