import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  CircleSlash,
  Flame,
  MoonStar,
  PartyPopper,
  Snowflake,
  Sparkles,
} from 'lucide-react';
import { useAppearance } from '@/context/ThemeContext';
import { AppearanceSwitcher } from '@/components/ui/AppearanceSwitcher';
import {
  FESTIVE_MODE_LABEL_KEYS,
  FESTIVE_THEME_MODES,
  FESTIVE_THEME_SPECS,
  type FestiveThemeMode,
} from '@/lib/festiveThemes';

const MODE_ICONS: Record<FestiveThemeMode, typeof Sparkles> = {
  none: CircleSlash,
  auto: Sparkles,
  christmas: Snowflake,
  new_year: PartyPopper,
  hari_raya: MoonStar,
  deepavali: Flame,
};

function FestivePanelContent() {
  const { t } = useTranslation();
  const {
    festiveMode,
    resolvedFestive,
    festiveMotion,
    resolvedTheme,
    setFestiveMode,
    setFestiveMotion,
  } = useAppearance();

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-[var(--muted-foreground)]">
          {t('ux.festive.label')}
        </span>
        {resolvedFestive !== 'none' && (
          <button
            type="button"
            aria-pressed={festiveMotion}
            onClick={() => setFestiveMotion(!festiveMotion)}
            className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
              festiveMotion
                ? 'border-[var(--accent-1)]/30 bg-[var(--accent-soft)] text-[var(--accent-1)]'
                : 'border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--muted-foreground)]'
            }`}
          >
            <span>{t('ux.festive.effectsLabel')}:</span>
            <span>
              {festiveMotion ? t('ux.festive.effectsOn') : t('ux.festive.effectsOff')}
            </span>
          </button>
        )}
      </div>

      <div
        role="radiogroup"
        aria-label={t('ux.festive.label')}
        className="grid grid-cols-2 gap-1"
      >
        {FESTIVE_THEME_MODES.map((itemMode) => {
          const active = festiveMode === itemMode;
          const Icon = MODE_ICONS[itemMode];
          const swatch =
            itemMode !== 'none' && itemMode !== 'auto'
              ? resolvedTheme === 'dark'
                ? FESTIVE_THEME_SPECS[itemMode].swatchDark
                : FESTIVE_THEME_SPECS[itemMode].swatchLight
              : undefined;
          return (
            <button
              key={itemMode}
              type="button"
              role="radio"
              aria-checked={active}
              onClick={() => setFestiveMode(itemMode)}
              className={`flex min-h-10 sm:min-h-8 items-center gap-1.5 rounded-md border px-2 py-1 text-left text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                active
                  ? 'border-[var(--accent-1)]/40 bg-[var(--accent-soft)] text-[var(--foreground)]'
                  : 'border-[var(--border)] bg-[var(--card)] text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)]'
              }`}
            >
              <Icon
                className="h-3.5 w-3.5 shrink-0"
                style={swatch ? { color: swatch } : undefined}
                aria-hidden="true"
              />
              <span className="truncate">{t(FESTIVE_MODE_LABEL_KEYS[itemMode])}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

export function FestiveThemeSwitcher({
  variant = 'panel',
  align = 'right',
  showAppearanceToggle = false,
}: {
  variant?: 'panel' | 'popover';
  align?: 'left' | 'right';
  showAppearanceToggle?: boolean;
}) {
  const { t } = useTranslation();
  const { resolvedFestive } = useAppearance();
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (variant !== 'popover' || !open) return;
    const onMouseDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
      }
    };
    document.addEventListener('mousedown', onMouseDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onMouseDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [open, variant]);

  if (variant === 'panel') {
    return <FestivePanelContent />;
  }

  return (
    <div ref={containerRef} className="relative">
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        aria-haspopup="true"
        aria-expanded={open}
        aria-label={t('ux.festive.label')}
        title={t('ux.festive.label')}
        className={`relative inline-flex min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 sm:h-8 sm:w-8 shrink-0 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
          open
            ? 'border-[var(--accent-1)] bg-[var(--surface-subtle)] text-[var(--foreground)]'
            : 'border-[var(--border-strong)] bg-[var(--card)] text-[var(--muted-foreground)] hover:border-[var(--muted-foreground)] hover:text-[var(--foreground)]'
        }`}
      >
        <Sparkles className="h-4 w-4" aria-hidden="true" />
        {resolvedFestive !== 'none' && (
          <span
            aria-hidden="true"
            className="absolute top-2 right-2 sm:top-1 sm:right-1 h-1.5 w-1.5 rounded-full bg-[var(--accent-1)]"
          />
        )}
      </button>

      {open && (
        <div
          className={`animate-drop-in absolute mt-1.5 w-[min(17.5rem,calc(100vw-2rem))] rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-40 p-3 space-y-3 ${
            align === 'left' ? 'left-0' : 'right-0'
          }`}
        >
          {showAppearanceToggle && (
            <div className="pb-2.5 border-b border-[var(--border)]">
              <AppearanceSwitcher />
            </div>
          )}
          <FestivePanelContent />
        </div>
      )}
    </div>
  );
}
