/** Sunday-first storage (0–6); Monday-first display. */
export const DAY_INDICES = [0, 1, 2, 3, 4, 5, 6] as const;
export const DISPLAY_ORDER = [1, 2, 3, 4, 5, 6, 0] as const;

export const WEEKDAYS_ONLY: boolean[] = [false, true, true, true, true, true, false];
export const SUN_THU_WEEKDAYS: boolean[] = [true, true, true, true, true, false, false];
export const ALL_SEVEN_DAYS: boolean[] = [true, true, true, true, true, true, true];

/** Resolve a day's flag, defaulting to Mon–Fri when the company has no rows. */
export function isWorkingDay(
  days: { day_of_week: number; is_working_day: boolean }[],
  dow: number,
): boolean {
  const row = days.find((d) => d.day_of_week === dow);
  return row ? row.is_working_day : dow >= 1 && dow <= 5;
}

export function workingPattern(
  days: { day_of_week: number; is_working_day: boolean }[],
): boolean[] {
  return DAY_INDICES.map((dow) => isWorkingDay(days, dow));
}
