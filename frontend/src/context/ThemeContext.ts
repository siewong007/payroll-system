import { createContext, useContext } from 'react';
import type {
  CompanyFestiveThemeMode,
  FestiveThemeMode,
  ResolvedFestiveTheme,
} from '@/lib/festiveThemes';

export type AppearanceMode = 'light' | 'dark' | 'system';

export interface FestiveThemeController {
  canManage: boolean;
  saving: boolean;
  update: (mode: CompanyFestiveThemeMode, motion: boolean) => Promise<void>;
}

export interface ThemeContextValue {
  mode: AppearanceMode;
  resolvedTheme: 'light' | 'dark';
  setMode: (mode: AppearanceMode) => void;
  toggleTheme: () => void;
  festiveMode: CompanyFestiveThemeMode;
  effectiveFestiveMode: FestiveThemeMode;
  resolvedFestive: ResolvedFestiveTheme;
  festiveMotion: boolean;
  inheritsPlatformTheme: boolean;
  canManageFestiveTheme: boolean;
  festiveSaving: boolean;
  setFestiveMode: (mode: CompanyFestiveThemeMode) => void;
  setFestiveMotion: (enabled: boolean) => void;
  syncServerFestiveTheme: (
    mode: CompanyFestiveThemeMode,
    motion: boolean,
    effectiveMode?: FestiveThemeMode,
    effectiveMotion?: boolean,
  ) => void;
  setFestiveController: (controller: FestiveThemeController | null) => void;
}

export const ThemeContext = createContext<ThemeContextValue>({
  mode: 'light',
  resolvedTheme: 'light',
  setMode: () => undefined,
  toggleTheme: () => undefined,
  festiveMode: 'none',
  effectiveFestiveMode: 'none',
  resolvedFestive: 'none',
  festiveMotion: true,
  inheritsPlatformTheme: false,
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
