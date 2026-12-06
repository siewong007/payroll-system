import type { Employee, LeaveRequest } from '@/types';
import i18n from '@/i18n';

export function parseLocalDate(dateStr: string): Date {
  const [y, m, d] = dateStr.slice(0, 10).split('-').map(Number);
  return new Date(y, m - 1, d);
}

export function toIsoLocal(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** Sunday-first flags. Used when the company has no stored working-day rows. */
export const DEFAULT_WORKING_DAYS_OF_WEEK: boolean[] = [false, true, true, true, true, true, false];

export function workingDaysOfWeekFromConfig(
  config: { day_of_week: number; is_working_day: boolean }[],
): boolean[] {
  if (!config.length) return [...DEFAULT_WORKING_DAYS_OF_WEEK];
  const days = [false, false, false, false, false, false, false];
  for (const row of config) {
    if (row.day_of_week >= 0 && row.day_of_week <= 6) {
      days[row.day_of_week] = row.is_working_day;
    }
  }
  return days;
}

export function countWorkingDaysBetween(
  startStr: string,
  endStr: string,
  holidayDates: Set<string>,
  workingDaysOfWeek: boolean[] = DEFAULT_WORKING_DAYS_OF_WEEK,
): number {
  if (!startStr || !endStr) return 0;
  const start = parseLocalDate(startStr);
  const end = parseLocalDate(endStr);
  if (end < start) return 0;
  let count = 0;
  for (let d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) {
    const dow = d.getDay();
    if (!workingDaysOfWeek[dow]) continue;
    if (holidayDates.has(toIsoLocal(d))) continue;
    count += 1;
  }
  return count;
}

export function countCalendarDaysBetween(start: string, end: string): number {
  const s = new Date(`${start}T00:00:00Z`);
  const e = new Date(`${end}T00:00:00Z`);
  if (Number.isNaN(s.getTime()) || Number.isNaN(e.getTime()) || e < s) return 0;
  return Math.round((e.getTime() - s.getTime()) / 86_400_000) + 1;
}

/** A blank or earlier end date follows the start date so a one-day leave is start = end. */
export function syncLeaveEndDate(
  start: string,
  end: string,
  changed: 'start' | 'end',
): { start: string; end: string } {
  if (changed === 'start' && start && (!end || end < start)) {
    return { start, end: start };
  }
  if (changed === 'end' && start && end && end < start) {
    return { start, end: start };
  }
  return { start, end };
}

export function getLeaveEligibility(
  leaveType: string,
  profile: Employee | undefined,
): { eligible: boolean; reason?: string } {
  if (!profile) return { eligible: true };
  const name = leaveType.toLowerCase();

  if (name.includes('maternity')) {
    if (profile.gender !== 'female')
      return { eligible: false, reason: i18n.t('portal.leave.eligibilityFemale') };
  }

  if (name.includes('paternity')) {
    if (profile.gender !== 'male')
      return { eligible: false, reason: i18n.t('portal.leave.eligibilityMale') };
    if ((profile.num_children ?? 0) >= 5)
      return { eligible: false, reason: i18n.t('portal.leave.eligibilityChildren') };
  }

  if (name.includes('marriage')) {
    if (profile.marital_status === 'married')
      return { eligible: false, reason: i18n.t('portal.leave.eligibilityMarried') };
  }

  return { eligible: true };
}

export const canCancelLeave = (request: LeaveRequest) =>
  ['pending', 'approved', 'rejected'].includes(request.status);
export const canDeleteLeave = (request: LeaveRequest) =>
  request.status === 'cancelled' && !request.reviewed_at;
