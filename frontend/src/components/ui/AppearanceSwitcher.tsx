import { Monitor, Moon, Sun } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useAppearance, type AppearanceMode } from '@/context/ThemeContext';

const OPTIONS: { mode: AppearanceMode; icon: typeof Sun; labelKey: string }[] = [
  { mode: 'light', icon: Sun, labelKey: 'ux.appearance.light' },
  { mode: 'dark', icon: Moon, labelKey: 'ux.appearance.dark' },
  { mode: 'system', icon: Monitor, labelKey: 'ux.appearance.system' },
];

export function ThemeModeToggle() {
  const { t } = useTranslation();
  const { resolvedTheme, toggleTheme } = useAppearance();

  return (
    <button
      type="button"
      onClick={toggleTheme}
      aria-label={t('ux.auth.toggleTheme')}
      title={t('ux.auth.toggleTheme')}
      className="inline-flex min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 sm:h-8 sm:w-8 shrink-0 items-center justify-center rounded-md border border-[var(--border-strong)] bg-[var(--card)] text-[var(--muted-foreground)] transition-colors hover:border-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
    >
      {resolvedTheme === 'dark' ? (
        <Sun className="h-4 w-4" aria-hidden="true" />
      ) : (
        <Moon className="h-4 w-4" aria-hidden="true" />
      )}
    </button>
  );
}

export function AppearanceSwitcher({ darkRail = false }: { darkRail?: boolean }) {
  const { t } = useTranslation();
  const { mode, setMode } = useAppearance();

  return (
    <div
      role="group"
      aria-label={t('ux.appearance.label')}
      className={`flex w-full items-center rounded-md p-0.5 text-xs ${
        darkRail
          ? 'bg-white/[0.06] border border-white/10'
          : 'bg-[var(--surface-subtle)] border border-[var(--border)]'
      }`}
    >
      {OPTIONS.map(({ mode: itemMode, icon: Icon, labelKey }) => {
        const active = mode === itemMode;
        return (
          <button
            key={itemMode}
            type="button"
            onClick={() => setMode(itemMode)}
            aria-pressed={active}
            className={`flex flex-1 min-h-11 sm:min-h-8 items-center justify-center gap-1.5 rounded-[5px] px-2.5 py-1.5 font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
              active
                ? darkRail
                  ? 'bg-white/15 text-white'
                  : 'bg-[var(--card)] text-[var(--foreground)] shadow-[0_1px_2px_rgba(0,0,0,0.05)]'
                : darkRail
                  ? 'text-zinc-400 hover:text-zinc-200'
                  : 'text-[var(--muted-foreground)] hover:text-[var(--foreground)]'
            }`}
          >
            <Icon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            <span className="truncate">{t(labelKey)}</span>
          </button>
        );
      })}
    </div>
  );
}
