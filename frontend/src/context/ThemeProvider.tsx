import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { ThemeContext, type AppearanceMode, type ThemeContextValue } from './ThemeContext';
import {
  FESTIVE_MOTION_STORAGE_KEY,
  FESTIVE_STORAGE_KEY,
  getMetaThemeColor,
  isFestiveThemeMode,
  resolveFestiveTheme,
  type FestiveThemeMode,
} from '@/lib/festiveThemes';

const STORAGE_KEY = 'payroll-appearance';

function readStoredMode(): AppearanceMode {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === 'light' || raw === 'dark' || raw === 'system') {
      return raw;
    }
  } catch {
    // Ignore storage access errors in restricted/test environments.
  }
  return 'system';
}

function readStoredFestiveMode(): FestiveThemeMode {
  try {
    const raw = localStorage.getItem(FESTIVE_STORAGE_KEY);
    if (isFestiveThemeMode(raw)) {
      return raw;
    }
  } catch {
    // Ignore storage access errors in restricted/test environments.
  }
  return 'none';
}

function readStoredFestiveMotion(): boolean {
  try {
    return localStorage.getItem(FESTIVE_MOTION_STORAGE_KEY) !== 'false';
  } catch {
    return true;
  }
}

function detectSystemDark(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<AppearanceMode>(() => readStoredMode());
  const [systemDark, setSystemDark] = useState<boolean>(() => detectSystemDark());
  const [festiveMode, setFestiveModeState] = useState<FestiveThemeMode>(() => readStoredFestiveMode());
  const [festiveMotion, setFestiveMotionState] = useState<boolean>(() => readStoredFestiveMotion());
  const switchTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
    const media = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    media.addEventListener?.('change', onChange);
    return () => media.removeEventListener?.('change', onChange);
  }, []);

  useEffect(() => {
    return () => {
      if (switchTimerRef.current !== null) {
        window.clearTimeout(switchTimerRef.current);
      }
      if (typeof document !== 'undefined') {
        document.documentElement.classList.remove('theme-switching');
      }
    };
  }, []);

  const triggerThemeTransition = useCallback(() => {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    root.classList.add('theme-switching');
    if (switchTimerRef.current !== null) {
      window.clearTimeout(switchTimerRef.current);
    }
    switchTimerRef.current = window.setTimeout(() => {
      root.classList.remove('theme-switching');
      switchTimerRef.current = null;
    }, 180);
  }, []);

  const resolvedTheme: 'light' | 'dark' =
    mode === 'system' ? (systemDark ? 'dark' : 'light') : mode;

  const resolvedFestive = useMemo(() => resolveFestiveTheme(festiveMode), [festiveMode]);

  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle('dark', resolvedTheme === 'dark');
    if (resolvedFestive === 'none') {
      root.removeAttribute('data-festive-theme');
    } else {
      root.setAttribute('data-festive-theme', resolvedFestive);
    }
    const themeColorMeta = document.querySelector('meta[name="theme-color"]');
    if (themeColorMeta) {
      themeColorMeta.setAttribute('content', getMetaThemeColor(resolvedTheme, resolvedFestive));
    }
    const statusBarMeta = document.querySelector(
      'meta[name="apple-mobile-web-app-status-bar-style"]',
    );
    if (statusBarMeta) {
      statusBarMeta.setAttribute(
        'content',
        resolvedTheme === 'dark' ? 'black-translucent' : 'default',
      );
    }
  }, [resolvedFestive, resolvedTheme]);

  const setMode = useCallback(
    (next: AppearanceMode) => {
      triggerThemeTransition();
      setModeState(next);
      try {
        localStorage.setItem(STORAGE_KEY, next);
      } catch {
        // Ignore storage access errors.
      }
    },
    [triggerThemeTransition],
  );

  const toggleTheme = useCallback(() => {
    setMode(resolvedTheme === 'dark' ? 'light' : 'dark');
  }, [resolvedTheme, setMode]);

  const setFestiveMode = useCallback(
    (next: FestiveThemeMode) => {
      triggerThemeTransition();
      setFestiveModeState(next);
      try {
        localStorage.setItem(FESTIVE_STORAGE_KEY, next);
      } catch {
        // Ignore storage access errors.
      }
    },
    [triggerThemeTransition],
  );

  const setFestiveMotion = useCallback((enabled: boolean) => {
    setFestiveMotionState(enabled);
    try {
      localStorage.setItem(FESTIVE_MOTION_STORAGE_KEY, String(enabled));
    } catch {
      // Ignore storage access errors.
    }
  }, []);

  const value = useMemo<ThemeContextValue>(
    () => ({
      mode,
      resolvedTheme,
      setMode,
      toggleTheme,
      festiveMode,
      resolvedFestive,
      festiveMotion,
      setFestiveMode,
      setFestiveMotion,
    }),
    [
      festiveMode,
      festiveMotion,
      mode,
      resolvedFestive,
      resolvedTheme,
      setFestiveMode,
      setFestiveMotion,
      setMode,
      toggleTheme,
    ],
  );

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}
