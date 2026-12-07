import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  ThemeContext,
  type AppearanceMode,
  type FestiveThemeController,
  type ThemeContextValue,
} from './ThemeContext';
import {
  getMetaThemeColor,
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

function detectSystemDark(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

export interface ThemeProviderProps {
  children: ReactNode;
  initialFestiveMode?: FestiveThemeMode;
  initialFestiveMotion?: boolean;
  initialCanManageFestive?: boolean;
}

export function ThemeProvider({
  children,
  initialFestiveMode = 'none',
  initialFestiveMotion = true,
  initialCanManageFestive = false,
}: ThemeProviderProps) {
  const [mode, setModeState] = useState<AppearanceMode>(() => readStoredMode());
  const [systemDark, setSystemDark] = useState<boolean>(() => detectSystemDark());
  const [festiveMode, setFestiveModeState] = useState<FestiveThemeMode>(initialFestiveMode);
  const [festiveMotion, setFestiveMotionState] = useState<boolean>(initialFestiveMotion);
  const [controller, setControllerState] = useState<FestiveThemeController | null>(null);
  const festiveModeRef = useRef<FestiveThemeMode>(festiveMode);
  const festiveMotionRef = useRef<boolean>(festiveMotion);
  const controllerRef = useRef<FestiveThemeController | null>(null);
  const switchTimerRef = useRef<number | null>(null);

  useEffect(() => {
    festiveModeRef.current = festiveMode;
  }, [festiveMode]);

  useEffect(() => {
    festiveMotionRef.current = festiveMotion;
  }, [festiveMotion]);

  useEffect(() => {
    controllerRef.current = controller;
  }, [controller]);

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

  const canManageFestiveTheme = controller ? controller.canManage : initialCanManageFestive;
  const festiveSaving = controller?.saving ?? false;

  const setFestiveMode = useCallback(
    (next: FestiveThemeMode) => {
      const ctrl = controllerRef.current;
      const canManage = ctrl ? ctrl.canManage : initialCanManageFestive;
      if (!canManage || ctrl?.saving) return;
      triggerThemeTransition();
      setFestiveModeState(next);
      festiveModeRef.current = next;
      if (ctrl) {
        void ctrl.update(next, festiveMotionRef.current);
      }
    },
    [initialCanManageFestive, triggerThemeTransition],
  );

  const setFestiveMotion = useCallback(
    (enabled: boolean) => {
      const ctrl = controllerRef.current;
      const canManage = ctrl ? ctrl.canManage : initialCanManageFestive;
      if (!canManage || ctrl?.saving) return;
      setFestiveMotionState(enabled);
      festiveMotionRef.current = enabled;
      if (ctrl) {
        void ctrl.update(festiveModeRef.current, enabled);
      }
    },
    [initialCanManageFestive],
  );

  const syncServerFestiveTheme = useCallback(
    (nextMode: FestiveThemeMode, nextMotion: boolean) => {
      if (festiveModeRef.current !== nextMode) {
        triggerThemeTransition();
      }
      festiveModeRef.current = nextMode;
      festiveMotionRef.current = nextMotion;
      setFestiveModeState(nextMode);
      setFestiveMotionState(nextMotion);
    },
    [triggerThemeTransition],
  );

  const setFestiveController = useCallback((next: FestiveThemeController | null) => {
    controllerRef.current = next;
    setControllerState(next);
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
      canManageFestiveTheme,
      festiveSaving,
      setFestiveMode,
      setFestiveMotion,
      syncServerFestiveTheme,
      setFestiveController,
    }),
    [
      canManageFestiveTheme,
      festiveMode,
      festiveMotion,
      festiveSaving,
      mode,
      resolvedFestive,
      resolvedTheme,
      setFestiveController,
      setFestiveMode,
      setFestiveMotion,
      setMode,
      syncServerFestiveTheme,
      toggleTheme,
    ],
  );

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}
