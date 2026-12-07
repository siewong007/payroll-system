import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Check,
  CircleSlash,
  Flame,
  Globe,
  MoonStar,
  PartyPopper,
  Snowflake,
  Sparkles,
} from 'lucide-react';
import { useAppearance } from '@/context/ThemeContext';
import { AppearanceSwitcher } from '@/components/ui/AppearanceSwitcher';
import {
  COMPANY_FESTIVE_THEME_MODES,
  FESTIVE_MODE_DESC_KEYS,
  FESTIVE_MODE_LABEL_KEYS,
  FESTIVE_THEME_MODES,
  FESTIVE_THEME_SPECS,
  type CompanyFestiveThemeMode,
  type FestiveThemeMode,
  type ResolvedFestiveTheme,
} from '@/lib/festiveThemes';

const MODE_ICONS: Record<CompanyFestiveThemeMode, typeof Sparkles> = {
  inherit: Globe,
  none: CircleSlash,
  auto: Sparkles,
  christmas: Snowflake,
  new_year: PartyPopper,
  chinese_new_year: Flame,
  hari_raya: MoonStar,
  deepavali: Flame,
};

interface PreviewVisual {
  bgLight: string;
  bgDark: string;
  accentLight: string;
  accentDark: string;
  cardBorderLight: string;
  cardBorderDark: string;
}

const PREVIEW_VISUALS: Record<CompanyFestiveThemeMode, PreviewVisual> = {
  inherit: {
    bgLight: 'linear-gradient(135deg, #eef2ff 0%, #f8fafc 55%, #e2e8f0 100%)',
    bgDark: 'linear-gradient(135deg, #172554 0%, #0f172a 60%, #1e293b 100%)',
    accentLight: '#1b2e4b',
    accentDark: '#93c5fd',
    cardBorderLight: 'rgba(27, 46, 75, 0.22)',
    cardBorderDark: 'rgba(147, 197, 253, 0.28)',
  },
  none: {
    bgLight: 'linear-gradient(135deg, #fafafa 0%, #f4f4f5 100%)',
    bgDark: 'linear-gradient(135deg, #18181b 0%, #09090b 100%)',
    accentLight: '#3f3f46',
    accentDark: '#a1a1aa',
    cardBorderLight: 'rgba(113, 113, 122, 0.24)',
    cardBorderDark: 'rgba(161, 161, 170, 0.24)',
  },
  auto: {
    bgLight: 'linear-gradient(135deg, #fef3c7 0%, #e0f2fe 52%, #d1fae5 100%)',
    bgDark: 'linear-gradient(135deg, #1e1b4b 0%, #064e3b 55%, #451a03 100%)',
    accentLight: '#047857',
    accentDark: '#fde68a',
    cardBorderLight: 'rgba(4, 120, 87, 0.24)',
    cardBorderDark: 'rgba(253, 230, 138, 0.28)',
  },
  christmas: {
    bgLight: 'radial-gradient(circle at 20% 20%, rgba(186,230,253,0.9), transparent 60%), linear-gradient(135deg, #edf6ff 0%, #e2f2eb 100%)',
    bgDark: 'radial-gradient(circle at 22% 20%, rgba(20,83,45,0.75), transparent 65%), linear-gradient(135deg, #09131c 0%, #0d1f19 100%)',
    accentLight: '#14532d',
    accentDark: '#86efac',
    cardBorderLight: 'rgba(20, 83, 45, 0.24)',
    cardBorderDark: 'rgba(134, 239, 172, 0.28)',
  },
  new_year: {
    bgLight: 'radial-gradient(circle at 82% 20%, rgba(230,198,117,0.45), transparent 58%), linear-gradient(135deg, #f8f6ef 0%, #eae8f5 100%)',
    bgDark: 'radial-gradient(circle at 80% 18%, rgba(230,198,117,0.28), transparent 58%), linear-gradient(135deg, #0d1024 0%, #191c3a 100%)',
    accentLight: '#312e81',
    accentDark: '#e6c675',
    cardBorderLight: 'rgba(49, 46, 129, 0.24)',
    cardBorderDark: 'rgba(230, 198, 117, 0.30)',
  },
  chinese_new_year: {
    bgLight: 'radial-gradient(circle at 82% 22%, rgba(245,158,11,0.34), transparent 58%), linear-gradient(135deg, #fdf3ec 0%, #fce8e6 100%)',
    bgDark: 'radial-gradient(circle at 82% 22%, rgba(251,191,36,0.26), transparent 58%), linear-gradient(135deg, #3b0a0e 0%, #1c080a 100%)',
    accentLight: '#991b1b',
    accentDark: '#fbbf24',
    cardBorderLight: 'rgba(153, 27, 27, 0.25)',
    cardBorderDark: 'rgba(251, 191, 36, 0.32)',
  },
  hari_raya: {
    bgLight: 'radial-gradient(circle at 82% 22%, rgba(212,175,55,0.28), transparent 58%), linear-gradient(135deg, #edf8f3 0%, #e1f2eb 100%)',
    bgDark: 'radial-gradient(circle at 82% 22%, rgba(230,198,117,0.22), transparent 58%), linear-gradient(135deg, #072219 0%, #091712 100%)',
    accentLight: '#047857',
    accentDark: '#34d399',
    cardBorderLight: 'rgba(4, 120, 87, 0.25)',
    cardBorderDark: 'rgba(52, 211, 153, 0.30)',
  },
  deepavali: {
    bgLight: 'radial-gradient(circle at 82% 22%, rgba(251,191,36,0.36), transparent 58%), linear-gradient(135deg, #fcf4e6 0%, #fbe9dc 100%)',
    bgDark: 'radial-gradient(circle at 82% 22%, rgba(251,191,36,0.28), transparent 58%), linear-gradient(135deg, #2d120a 0%, #160a07 100%)',
    accentLight: '#9a3412',
    accentDark: '#fbbf24',
    cardBorderLight: 'rgba(154, 52, 18, 0.25)',
    cardBorderDark: 'rgba(251, 191, 36, 0.32)',
  },
};

function ThemePreviewArt({
  mode,
  accent,
}: {
  mode: CompanyFestiveThemeMode;
  accent: string;
}) {
  if (mode === 'christmas') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g stroke={accent} strokeWidth="1.4" strokeLinecap="round" opacity="0.72">
          <line x1="48" y1="8" x2="48" y2="30" />
          <line x1="38.5" y1="13.5" x2="57.5" y2="24.5" />
          <line x1="57.5" y1="13.5" x2="38.5" y2="24.5" />
          <circle cx="48" cy="19" r="3.2" fill="none" />
        </g>
        <circle cx="14" cy="11" r="2" fill={accent} opacity="0.35" />
        <circle cx="26" cy="29" r="1.5" fill={accent} opacity="0.45" />
      </svg>
    );
  }
  if (mode === 'new_year') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g fill={accent} opacity="0.78">
          <path d="M48 6 L49.6 15.4 L59 17 L49.6 18.6 L48 28 L46.4 18.6 L37 17 L46.4 15.4 Z" />
          <path d="M22 10 L23 14 L27 15 L23 16 L22 20 L21 16 L17 15 L21 14 Z" opacity="0.55" />
        </g>
        <circle cx="48" cy="17" r="12" fill="none" stroke={accent} strokeDasharray="2 3" opacity="0.45" />
      </svg>
    );
  }
  if (mode === 'chinese_new_year') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g stroke={accent} strokeWidth="1.2" opacity="0.82">
          <line x1="49" y1="2" x2="49" y2="8" />
          <ellipse cx="49" cy="17" rx="8.5" ry="7.5" fill="#dc2626" fillOpacity="0.82" />
          <ellipse cx="49" cy="17" rx="4" ry="7.5" fill="none" />
          <rect x="46" y="8.5" width="6" height="2" fill={accent} stroke="none" />
          <rect x="46" y="23.5" width="6" height="2" fill={accent} stroke="none" />
          <line x1="47.5" y1="25.5" x2="47" y2="33" />
          <line x1="49" y1="25.5" x2="49" y2="34" />
          <line x1="50.5" y1="25.5" x2="51" y2="33" />
        </g>
        <circle cx="17" cy="14" r="2.2" fill={accent} opacity="0.45" />
        <circle cx="25" cy="27" r="1.6" fill="#dc2626" opacity="0.45" />
      </svg>
    );
  }
  if (mode === 'hari_raya') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g opacity="0.78">
          <path
            d="M49 9 A9 9 0 1 0 56 24 A7 7 0 1 1 49 9 Z"
            fill={accent}
          />
          <rect
            x="40"
            y="11"
            width="12"
            height="12"
            fill="none"
            stroke={accent}
            strokeWidth="1"
            opacity="0.4"
            transform="rotate(45 46 17)"
          />
          <circle cx="53" cy="15" r="1.7" fill="#d4af37" />
        </g>
      </svg>
    );
  }
  if (mode === 'deepavali') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g opacity="0.8">
          <path d="M48 7 C52 13, 52 19, 48 22 C44 19, 44 13, 48 7 Z" fill="#fbbf24" />
          <path d="M40 22 Q48 27 56 22 Q53 29 48 29 Q43 29 40 22 Z" fill={accent} />
          <circle cx="48" cy="17" r="13" fill="none" stroke={accent} strokeDasharray="2 3" opacity="0.45" />
        </g>
      </svg>
    );
  }
  if (mode === 'inherit') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g stroke={accent} strokeWidth="1.2" fill="none" opacity="0.72">
          <circle cx="48" cy="19" r="9.5" />
          <ellipse cx="48" cy="19" rx="4.5" ry="9.5" />
          <line x1="38.5" y1="19" x2="57.5" y2="19" />
        </g>
      </svg>
    );
  }
  if (mode === 'auto') {
    return (
      <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
        <g fill={accent} opacity="0.75">
          <path d="M47 9 L48.8 16.2 L56 18 L48.8 19.8 L47 27 L45.2 19.8 L38 18 L45.2 16.2 Z" />
          <circle cx="24" cy="14" r="2.2" opacity="0.55" />
          <circle cx="31" cy="28" r="1.6" opacity="0.45" />
        </g>
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 64 40" className="h-full w-full" aria-hidden="true">
      <line x1="40" y1="26" x2="55" y2="11" stroke={accent} strokeWidth="1.4" strokeLinecap="round" opacity="0.45" />
      <circle cx="47.5" cy="18.5" r="8" fill="none" stroke={accent} strokeWidth="1.2" opacity="0.45" />
    </svg>
  );
}

export interface FestiveThemeControlsProps {
  festiveMode: CompanyFestiveThemeMode;
  effectiveMode?: FestiveThemeMode;
  resolvedFestive: ResolvedFestiveTheme;
  festiveMotion: boolean;
  inheritsPlatform?: boolean;
  allowInherit?: boolean;
  layout?: 'compact' | 'gallery';
  disabled?: boolean;
  label?: string;
  description?: string;
  onSelectMode: (mode: CompanyFestiveThemeMode) => void;
  onToggleMotion: (enabled: boolean) => void;
}

export function FestiveThemeControls({
  festiveMode,
  effectiveMode,
  resolvedFestive,
  festiveMotion,
  inheritsPlatform = false,
  allowInherit = true,
  layout = 'compact',
  disabled = false,
  label,
  description,
  onSelectMode,
  onToggleMotion,
}: FestiveThemeControlsProps) {
  const { t } = useTranslation();
  const { resolvedTheme } = useAppearance();
  const groupLabel = label ?? t('ux.festive.label');
  const options: readonly CompanyFestiveThemeMode[] = allowInherit
    ? COMPANY_FESTIVE_THEME_MODES
    : FESTIVE_THEME_MODES;
  const effectiveDisplay = effectiveMode ?? (festiveMode === 'inherit' ? 'none' : festiveMode);
  const effectiveLabel = t(FESTIVE_MODE_LABEL_KEYS[effectiveDisplay]);
  const motionManagedExternally = allowInherit && inheritsPlatform;

  const motionToggle =
    resolvedFestive !== 'none' ? (
      motionManagedExternally ? (
        <span className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] font-medium text-[var(--muted-foreground)]">
          {t('ux.festive.effectsManagedByPlatform')}
        </span>
      ) : (
        <button
          type="button"
          disabled={disabled}
          aria-pressed={festiveMotion}
          onClick={() => onToggleMotion(!festiveMotion)}
          className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium border transition-colors disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
            festiveMotion
              ? 'border-[var(--accent-1)]/35 bg-[var(--accent-soft)] text-[var(--accent-1)]'
              : 'border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--muted-foreground)]'
          }`}
        >
          <span>{t('ux.festive.effectsLabel')}:</span>
          <span>
            {festiveMotion ? t('ux.festive.effectsOn') : t('ux.festive.effectsOff')}
          </span>
        </button>
      )
    ) : null;

  if (layout === 'gallery') {
    return (
      <div className="space-y-3.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs font-medium text-[var(--muted-foreground)]">
              {groupLabel}
            </span>
            {allowInherit && (
              <span className="inline-flex items-center rounded-full border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--foreground)]">
                {inheritsPlatform
                  ? t('ux.festive.followingPlatform', { theme: effectiveLabel })
                  : t('ux.festive.companyOverride')}
              </span>
            )}
          </div>
          {motionToggle}
        </div>

        {description && (
          <p className="text-xs text-[var(--subtle-foreground)] leading-relaxed">
            {description}
          </p>
        )}

        <div
          role="radiogroup"
          aria-label={groupLabel}
          className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 2xl:grid-cols-4 gap-3"
        >
          {options.map((itemMode) => {
            const active = festiveMode === itemMode;
            const title = t(FESTIVE_MODE_LABEL_KEYS[itemMode]);
            const visual = PREVIEW_VISUALS[itemMode];
            const accent = resolvedTheme === 'dark' ? visual.accentDark : visual.accentLight;
            const bg = resolvedTheme === 'dark' ? visual.bgDark : visual.bgLight;
            const cardBorder =
              resolvedTheme === 'dark' ? visual.cardBorderDark : visual.cardBorderLight;

            return (
              <button
                key={itemMode}
                type="button"
                role="radio"
                aria-checked={active}
                aria-label={title}
                disabled={disabled}
                onClick={() => onSelectMode(itemMode)}
                className={`group flex flex-col overflow-hidden rounded-xl border text-left transition-all disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  active
                    ? 'border-[var(--accent-1)] bg-[var(--accent-soft)] ring-1 ring-[var(--accent-1)]/40 shadow-sm'
                    : 'border-[var(--border)] bg-[var(--card)] hover:border-[var(--border-strong)] hover:shadow-xs'
                }`}
              >
                <div
                  className="relative h-16 w-full overflow-hidden border-b border-[var(--border)]"
                  style={{ backgroundImage: bg }}
                >
                  <div className="pointer-events-none absolute inset-0">
                    <ThemePreviewArt mode={itemMode} accent={accent} />
                  </div>
                  {/* Simulated miniature frosted card floating inside preview */}
                  <div
                    className="absolute bottom-2 left-2.5 w-20 rounded-md px-2 py-1 backdrop-blur-[2px]"
                    style={{
                      backgroundColor:
                        resolvedTheme === 'dark'
                          ? 'rgba(15, 17, 24, 0.72)'
                          : 'rgba(255, 255, 255, 0.78)',
                      border: `1px solid ${cardBorder}`,
                    }}
                  >
                    <div
                      className="h-1.5 w-10 rounded-full"
                      style={{ backgroundColor: accent, opacity: 0.9 }}
                    />
                    <div
                      className="mt-1 h-1 w-14 rounded-full"
                      style={{
                        backgroundColor:
                          resolvedTheme === 'dark'
                            ? 'rgba(255,255,255,0.3)'
                            : 'rgba(15,23,42,0.2)',
                      }}
                    />
                  </div>
                  {itemMode === 'inherit' && inheritsPlatform && (
                    <span className="absolute top-2 left-2 inline-flex items-center rounded bg-[var(--card)]/90 border border-[var(--border)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--foreground)] shadow-2xs">
                      {effectiveLabel}
                    </span>
                  )}
                  {active && (
                    <span
                      className="absolute top-2 right-2 inline-flex h-5 w-5 items-center justify-center rounded-full shadow-xs"
                      style={{
                        backgroundColor: accent,
                        color: resolvedTheme === 'dark' ? '#09090b' : '#ffffff',
                      }}
                      aria-hidden="true"
                    >
                      <Check className="h-3 w-3 stroke-[2.5]" />
                    </span>
                  )}
                </div>
                <div className="flex flex-1 flex-col justify-between p-3">
                  <span className="text-xs font-semibold leading-snug text-[var(--foreground)]">
                    {title}
                  </span>
                  <p className="mt-1 text-[11px] leading-snug text-[var(--muted-foreground)]">
                    {t(FESTIVE_MODE_DESC_KEYS[itemMode])}
                  </p>
                </div>
              </button>
            );
          })}
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-[var(--muted-foreground)]">
          {groupLabel}
        </span>
        {motionToggle}
      </div>

      {description && (
        <p className="text-[11px] text-[var(--subtle-foreground)] leading-snug">
          {description}
        </p>
      )}

      <div
        role="radiogroup"
        aria-label={groupLabel}
        className="grid grid-cols-2 gap-1"
      >
        {options.map((itemMode) => {
          const active = festiveMode === itemMode;
          const Icon = MODE_ICONS[itemMode];
          const swatch =
            itemMode !== 'none' && itemMode !== 'auto' && itemMode !== 'inherit'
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
              disabled={disabled}
              onClick={() => onSelectMode(itemMode)}
              className={`flex min-h-10 sm:min-h-8 items-center gap-1.5 rounded-md border px-2 py-1 text-left text-xs font-medium leading-tight transition-colors disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                itemMode === 'inherit' ? 'col-span-2 ' : ''
              }${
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
              <span>{t(FESTIVE_MODE_LABEL_KEYS[itemMode])}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

function FestivePanelContent({
  showHint,
  layout = 'compact',
  allowInherit = true,
}: {
  showHint: boolean;
  layout?: 'compact' | 'gallery';
  allowInherit?: boolean;
}) {
  const { t } = useTranslation();
  const {
    festiveMode,
    effectiveFestiveMode,
    resolvedFestive,
    festiveMotion,
    inheritsPlatformTheme,
    festiveSaving,
    setFestiveMode,
    setFestiveMotion,
  } = useAppearance();

  return (
    <FestiveThemeControls
      festiveMode={festiveMode}
      effectiveMode={effectiveFestiveMode}
      resolvedFestive={resolvedFestive}
      festiveMotion={festiveMotion}
      inheritsPlatform={inheritsPlatformTheme}
      allowInherit={allowInherit}
      layout={layout}
      disabled={festiveSaving}
      description={showHint ? t('ux.festive.companyHint') : undefined}
      onSelectMode={setFestiveMode}
      onToggleMotion={setFestiveMotion}
    />
  );
}

export function FestiveThemeSwitcher({
  variant = 'panel',
  layout = 'compact',
  allowInherit = true,
  align = 'right',
  showAppearanceToggle = false,
  showHint = true,
}: {
  variant?: 'panel' | 'popover';
  layout?: 'compact' | 'gallery';
  allowInherit?: boolean;
  align?: 'left' | 'right';
  showAppearanceToggle?: boolean;
  showHint?: boolean;
}) {
  const { t } = useTranslation();
  const { resolvedFestive, canManageFestiveTheme } = useAppearance();
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!canManageFestiveTheme || variant !== 'popover' || !open) return;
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
  }, [canManageFestiveTheme, open, variant]);

  if (!canManageFestiveTheme) {
    return null;
  }

  if (variant === 'panel') {
    return (
      <FestivePanelContent
        showHint={showHint}
        layout={layout}
        allowInherit={allowInherit}
      />
    );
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
          className={`animate-drop-in absolute mt-1.5 w-[min(21rem,calc(100vw-2rem))] rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-40 p-3 space-y-3 ${
            align === 'left' ? 'left-0' : 'right-0'
          }`}
        >
          {showAppearanceToggle && (
            <div className="pb-2.5 border-b border-[var(--border)]">
              <AppearanceSwitcher />
            </div>
          )}
          <FestivePanelContent showHint={showHint} allowInherit={allowInherit} />
        </div>
      )}
    </div>
  );
}
