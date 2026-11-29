import { formatMYR } from '@/lib/format';
import type { LeaveType } from '@/types';

export const fmt = formatMYR;
export const getInitials = (name?: string | null) =>
  (name ?? '?')
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((p) => p[0] ?? '')
    .join('')
    .toUpperCase() || '?';
export const PER_PAGE = 20;
export const EMPTY_LEAVE_TYPES: LeaveType[] = [];

const OT_TYPE_MULTIPLIERS: Record<string, string> = {
  normal: '1.5x',
  rest_day: '2.0x',
  public_holiday: '3.0x',
};

export const otTypeMultiplier = (type: string) => OT_TYPE_MULTIPLIERS[type] || '';
