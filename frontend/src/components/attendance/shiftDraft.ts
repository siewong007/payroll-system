import { hhmm, type CellChoice, type EmployeeShiftDetail, type ShiftDayInput } from '@/api/shifts';

export const FIRST_ROSTER_DATE = '0001-01-01';
export const LAST_ROSTER_DATE = '9999-12-31';

export function validRosterDate(date: string) {
  return /^\d{4}-\d{2}-\d{2}$/.test(date) && date >= FIRST_ROSTER_DATE && date <= LAST_ROSTER_DATE;
}

export function addDays(date: string, offset: number) {
  const day = new Date(`${date}T00:00:00Z`);
  day.setUTCDate(day.getUTCDate() + offset);
  if (day.getUTCFullYear() < 1) return FIRST_ROSTER_DATE;
  if (day.getUTCFullYear() > 9999) return LAST_ROSTER_DATE;
  return day.toISOString().slice(0, 10);
}

/** Monday-first dates from `date` through Sunday of that week. */
export function datesThroughSunday(date: string) {
  const dates = [date];
  let cursor = date;
  while (new Date(`${cursor}T00:00:00Z`).getUTCDay() !== 0) {
    cursor = addDays(cursor, 1);
    dates.push(cursor);
  }
  return dates;
}

export function mondayOf(date: string) {
  const weekday = new Date(`${date}T00:00:00Z`).getUTCDay();
  return addDays(date, -((weekday + 6) % 7));
}

function versionOn(detail: EmployeeShiftDetail, date: string) {
  return detail.versions
    .filter((version) => version.effective_from <= date)
    .sort((left, right) => right.effective_from.localeCompare(left.effective_from))[0];
}

function keptDay(dayOfWeek: number, detail: EmployeeShiftDetail, date: string): ShiftDayInput {
  const day = versionOn(detail, date)?.days.find((item) => item.day_of_week === dayOfWeek);
  if (day?.mode === 'open' && day.shift_template_id)
    return { day_of_week: dayOfWeek, mode: 'open', shift_template_id: day.shift_template_id };
  if (!day || day.mode !== 'work') return { day_of_week: dayOfWeek, mode: day?.mode ?? 'default' };
  return {
    day_of_week: dayOfWeek,
    mode: 'work',
    start_time: hhmm(day.start_time) || '09:00',
    end_time: hhmm(day.end_time) || '18:00',
    grace_minutes: day.grace_minutes ?? 15,
    shift_template_id: day.shift_template_id || null,
  };
}

/** One weekly save that changes only `weekdays`, copying the rest from the version in force. */
export function saveBody(
  detail: EmployeeShiftDetail,
  effectiveFrom: string,
  weekdays: number[],
  choice: CellChoice,
): { effective_from: string; days: ShiftDayInput[] } {
  return {
    effective_from: effectiveFrom,
    days: Array.from({ length: 7 }, (_, dayOfWeek) => {
      if (!weekdays.includes(dayOfWeek)) return keptDay(dayOfWeek, detail, effectiveFrom);
      if (choice.mode !== 'template') return { day_of_week: dayOfWeek, mode: choice.mode };
      if (choice.template.is_open)
        return { day_of_week: dayOfWeek, mode: 'open', shift_template_id: choice.template.id };
      return {
        day_of_week: dayOfWeek,
        mode: 'work' as const,
        start_time: hhmm(choice.template.start_time),
        end_time: hhmm(choice.template.end_time),
        grace_minutes: choice.template.grace_minutes,
        shift_template_id: choice.template.id,
      };
    }),
  };
}
