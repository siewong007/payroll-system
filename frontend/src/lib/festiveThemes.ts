export type FestiveThemeMode =
  | 'none'
  | 'auto'
  | 'christmas'
  | 'new_year'
  | 'chinese_new_year'
  | 'hari_raya'
  | 'deepavali';

export type CompanyFestiveThemeMode = 'inherit' | FestiveThemeMode;

export type ResolvedFestiveTheme = Exclude<FestiveThemeMode, 'auto'>;

export type ActiveFestiveTheme = Exclude<ResolvedFestiveTheme, 'none'>;

export type FestiveEffectKind =
  | 'snowballs'
  | 'champagne_sparks'
  | 'cny_lanterns'
  | 'raya_geometry'
  | 'diya_glow';

export interface FestiveNativePalette {
  lightBackgroundHex: string;
  lightSurfaceHex: string;
  lightAccentHex: string;
  darkBackgroundHex: string;
  darkSurfaceHex: string;
  darkAccentHex: string;
  particlePrimaryHex: string;
  particleSecondaryHex: string;
  effectKind: FestiveEffectKind;
  densityPerMegapixel: number;
  maxParticles: number;
  speedRangePxPerSec: readonly [number, number];
}

export interface FestiveThemeSpec {
  id: ActiveFestiveTheme;
  labelKey: string;
  shortLabelKey: string;
  descriptionKey: string;
  themeColorLight: string;
  themeColorDark: string;
  swatchLight: string;
  swatchDark: string;
  nativePalette: FestiveNativePalette;
}

export const FESTIVE_STORAGE_KEY = 'payroll-festive-theme';
export const FESTIVE_MOTION_STORAGE_KEY = 'payroll-festive-motion';

export const FESTIVE_THEME_MODES: readonly FestiveThemeMode[] = [
  'none',
  'auto',
  'christmas',
  'new_year',
  'chinese_new_year',
  'hari_raya',
  'deepavali',
] as const;

export const COMPANY_FESTIVE_THEME_MODES: readonly CompanyFestiveThemeMode[] = [
  'inherit',
  ...FESTIVE_THEME_MODES,
] as const;

export const FESTIVE_MODE_LABEL_KEYS: Record<CompanyFestiveThemeMode, string> = {
  inherit: 'ux.festive.inherit',
  none: 'ux.festive.none',
  auto: 'ux.festive.auto',
  christmas: 'ux.festive.christmas',
  new_year: 'ux.festive.newYear',
  chinese_new_year: 'ux.festive.chineseNewYear',
  hari_raya: 'ux.festive.hariRaya',
  deepavali: 'ux.festive.deepavali',
};

export const FESTIVE_MODE_DESC_KEYS: Record<CompanyFestiveThemeMode, string> = {
  inherit: 'ux.festive.descInherit',
  none: 'ux.festive.descNone',
  auto: 'ux.festive.descAuto',
  christmas: 'ux.festive.descChristmas',
  new_year: 'ux.festive.descNewYear',
  chinese_new_year: 'ux.festive.descChineseNewYear',
  hari_raya: 'ux.festive.descHariRaya',
  deepavali: 'ux.festive.descDeepavali',
};

export const FESTIVE_THEME_SPECS: Record<ActiveFestiveTheme, FestiveThemeSpec> = {
  christmas: {
    id: 'christmas',
    labelKey: 'ux.festive.christmas',
    shortLabelKey: 'ux.festive.christmas',
    descriptionKey: 'ux.festive.label',
    themeColorLight: '#14532d',
    themeColorDark: '#080b10',
    swatchLight: '#14532d',
    swatchDark: '#86efac',
    nativePalette: {
      lightBackgroundHex: '#f5f8fb',
      lightSurfaceHex: '#ffffff',
      lightAccentHex: '#14532d',
      darkBackgroundHex: '#080b10',
      darkSurfaceHex: '#10151d',
      darkAccentHex: '#86efac',
      particlePrimaryHex: '#ffffff',
      particleSecondaryHex: '#bfd3e6',
      effectKind: 'snowballs',
      densityPerMegapixel: 24,
      maxParticles: 42,
      speedRangePxPerSec: [18, 48],
    },
  },
  new_year: {
    id: 'new_year',
    labelKey: 'ux.festive.newYear',
    shortLabelKey: 'ux.festive.newYear',
    descriptionKey: 'ux.festive.descNewYear',
    themeColorLight: '#1e293b',
    themeColorDark: '#08090f',
    swatchLight: '#312e81',
    swatchDark: '#e6c675',
    nativePalette: {
      lightBackgroundHex: '#f8f7f4',
      lightSurfaceHex: '#ffffff',
      lightAccentHex: '#312e81',
      darkBackgroundHex: '#08090f',
      darkSurfaceHex: '#10121c',
      darkAccentHex: '#e6c675',
      particlePrimaryHex: '#e6c675',
      particleSecondaryHex: '#818cf8',
      effectKind: 'champagne_sparks',
      densityPerMegapixel: 22,
      maxParticles: 36,
      speedRangePxPerSec: [14, 34],
    },
  },
  chinese_new_year: {
    id: 'chinese_new_year',
    labelKey: 'ux.festive.chineseNewYear',
    shortLabelKey: 'ux.festive.chineseNewYear',
    descriptionKey: 'ux.festive.descChineseNewYear',
    themeColorLight: '#991b1b',
    themeColorDark: '#110708',
    swatchLight: '#b91c1c',
    swatchDark: '#fbbf24',
    nativePalette: {
      lightBackgroundHex: '#fdf8f4',
      lightSurfaceHex: '#ffffff',
      lightAccentHex: '#991b1b',
      darkBackgroundHex: '#110708',
      darkSurfaceHex: '#1b0d0e',
      darkAccentHex: '#fbbf24',
      particlePrimaryHex: '#fbbf24',
      particleSecondaryHex: '#ef4444',
      effectKind: 'cny_lanterns',
      densityPerMegapixel: 20,
      maxParticles: 34,
      speedRangePxPerSec: [12, 30],
    },
  },
  hari_raya: {
    id: 'hari_raya',
    labelKey: 'ux.festive.hariRaya',
    shortLabelKey: 'ux.festive.hariRaya',
    descriptionKey: 'ux.festive.label',
    themeColorLight: '#047857',
    themeColorDark: '#070d0b',
    swatchLight: '#047857',
    swatchDark: '#34d399',
    nativePalette: {
      lightBackgroundHex: '#f4f8f6',
      lightSurfaceHex: '#ffffff',
      lightAccentHex: '#047857',
      darkBackgroundHex: '#070d0b',
      darkSurfaceHex: '#0e1714',
      darkAccentHex: '#34d399',
      particlePrimaryHex: '#34d399',
      particleSecondaryHex: '#d4af37',
      effectKind: 'raya_geometry',
      densityPerMegapixel: 18,
      maxParticles: 30,
      speedRangePxPerSec: [10, 26],
    },
  },
  deepavali: {
    id: 'deepavali',
    labelKey: 'ux.festive.deepavali',
    shortLabelKey: 'ux.festive.deepavali',
    descriptionKey: 'ux.festive.label',
    themeColorLight: '#9a3412',
    themeColorDark: '#0d0908',
    swatchLight: '#9a3412',
    swatchDark: '#fbbf24',
    nativePalette: {
      lightBackgroundHex: '#fbf8f3',
      lightSurfaceHex: '#ffffff',
      lightAccentHex: '#9a3412',
      darkBackgroundHex: '#0d0908',
      darkSurfaceHex: '#17110f',
      darkAccentHex: '#fbbf24',
      particlePrimaryHex: '#fbbf24',
      particleSecondaryHex: '#f97316',
      effectKind: 'diya_glow',
      densityPerMegapixel: 20,
      maxParticles: 32,
      speedRangePxPerSec: [12, 28],
    },
  },
};

interface DateWindow {
  start: string;
  end: string;
}

const CHINESE_NEW_YEAR_WINDOWS: readonly DateWindow[] = [
  { start: '2025-01-25', end: '2025-02-07' },
  { start: '2026-02-13', end: '2026-02-26' },
  { start: '2027-02-02', end: '2027-02-15' },
  { start: '2028-01-22', end: '2028-02-04' },
  { start: '2029-02-09', end: '2029-02-22' },
  { start: '2030-01-30', end: '2030-02-12' },
];

const HARI_RAYA_WINDOWS: readonly DateWindow[] = [
  { start: '2025-03-26', end: '2025-04-07' },
  { start: '2026-03-15', end: '2026-03-27' },
  { start: '2027-03-04', end: '2027-03-16' },
  { start: '2028-02-21', end: '2028-03-04' },
  { start: '2029-02-09', end: '2029-02-21' },
  { start: '2030-01-30', end: '2030-02-11' },
];

const DEEPAVALI_WINDOWS: readonly DateWindow[] = [
  { start: '2025-10-15', end: '2025-10-24' },
  { start: '2026-11-03', end: '2026-11-12' },
  { start: '2027-10-24', end: '2027-11-02' },
  { start: '2028-10-12', end: '2028-10-21' },
  { start: '2029-10-31', end: '2029-11-09' },
  { start: '2030-10-21', end: '2030-10-30' },
];

function formatLocalIsoDate(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}

function inDateWindows(isoDate: string, windows: readonly DateWindow[]): boolean {
  return windows.some((w) => isoDate >= w.start && isoDate <= w.end);
}

export function isFestiveThemeMode(value: unknown): value is FestiveThemeMode {
  return (
    value === 'none' ||
    value === 'auto' ||
    value === 'christmas' ||
    value === 'new_year' ||
    value === 'chinese_new_year' ||
    value === 'hari_raya' ||
    value === 'deepavali'
  );
}

export function isCompanyFestiveThemeMode(value: unknown): value is CompanyFestiveThemeMode {
  return value === 'inherit' || isFestiveThemeMode(value);
}

export function resolveAutoFestiveTheme(date: Date = new Date()): ResolvedFestiveTheme {
  const month = date.getMonth() + 1;
  const day = date.getDate();

  if (month === 12 && day >= 15 && day <= 27) {
    return 'christmas';
  }

  if ((month === 12 && day >= 28) || (month === 1 && day <= 7)) {
    return 'new_year';
  }

  const iso = formatLocalIsoDate(date);
  if (inDateWindows(iso, HARI_RAYA_WINDOWS)) {
    return 'hari_raya';
  }

  if (inDateWindows(iso, CHINESE_NEW_YEAR_WINDOWS)) {
    return 'chinese_new_year';
  }

  if (inDateWindows(iso, DEEPAVALI_WINDOWS)) {
    return 'deepavali';
  }

  return 'none';
}

export function resolveFestiveTheme(
  mode: FestiveThemeMode,
  date: Date = new Date(),
): ResolvedFestiveTheme {
  return mode === 'auto' ? resolveAutoFestiveTheme(date) : mode;
}

export function getMetaThemeColor(
  resolvedTheme: 'light' | 'dark',
  resolvedFestive: ResolvedFestiveTheme,
): string {
  if (resolvedFestive === 'none') {
    return resolvedTheme === 'dark' ? '#09090b' : '#1B2E4B';
  }
  const spec = FESTIVE_THEME_SPECS[resolvedFestive];
  return resolvedTheme === 'dark' ? spec.themeColorDark : spec.themeColorLight;
}
