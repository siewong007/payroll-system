import type { Holiday, CreateHolidayRequest } from '@/types';

export const DAY_INDICES = [0, 1, 2, 3, 4, 5, 6];
export const HOLIDAY_TYPE_VALUES = ['public_holiday', 'company_holiday', 'replacement_leave', 'state_holiday'];

export function parseYmd(dateStr: string): { year: number; month: number; day: number } | null {
  const parts = dateStr.split('-');
  if (parts.length !== 3) return null;
  const [year, month, day] = parts.map(Number);
  if (!year || !month || !day) return null;
  return { year, month, day };
}

export function holidayChipClass(type: string) {
  if (type === 'public_holiday') {
    return 'bg-red-100 text-red-700 dark:bg-red-500/20 dark:text-red-300';
  }
  if (type === 'company_holiday') {
    return 'bg-blue-100 text-blue-700 dark:bg-blue-500/20 dark:text-blue-300';
  }
  if (type === 'replacement_leave') {
    return 'bg-green-100 text-green-700 dark:bg-emerald-500/20 dark:text-emerald-300';
  }
  return 'bg-yellow-100 text-yellow-700 dark:bg-amber-500/20 dark:text-amber-300';
}

export function holidayDotClass(type: string) {
  if (type === 'public_holiday') return 'bg-red-500 dark:bg-red-400';
  if (type === 'company_holiday') return 'bg-blue-500 dark:bg-blue-400';
  if (type === 'replacement_leave') return 'bg-green-500 dark:bg-emerald-400';
  return 'bg-yellow-500 dark:bg-amber-400';
}

export function emptyHolidayForm(holiday: Holiday | null, defaultDate = ''): CreateHolidayRequest {
  return holiday
    ? {
        name: holiday.name,
        date: holiday.date,
        holiday_type: holiday.holiday_type,
        description: holiday.description || '',
        is_recurring: holiday.is_recurring,
        state: holiday.state || '',
      }
    : {
        name: '',
        date: defaultDate,
        holiday_type: 'public_holiday',
        description: '',
        is_recurring: false,
        state: '',
      };
}
