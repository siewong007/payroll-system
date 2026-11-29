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

export function countWorkingDaysBetween(startStr: string, endStr: string, holidayDates: Set<string>): number {
  if (!startStr || !endStr) return 0;
  const start = parseLocalDate(startStr);
  const end = parseLocalDate(endStr);
  if (end < start) return 0;
  let count = 0;
  for (let d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) {
    const dow = d.getDay();
    if (dow === 0 || dow === 6) continue;
    if (holidayDates.has(toIsoLocal(d))) continue;
    count += 1;
  }
  return count;
}

export function getLeaveEligibility(
  leaveType: string,
  profile: Employee | undefined,
): { eligible: boolean; reason?: string } {
  if (!profile) return { eligible: true };
  const name = leaveType.toLowerCase();

  if (name.includes('maternity')) {
    if (profile.gender !== 'female') return { eligible: false, reason: i18n.t('portal.leave.eligibilityFemale') };
  }

  if (name.includes('paternity')) {
    if (profile.gender !== 'male') return { eligible: false, reason: i18n.t('portal.leave.eligibilityMale') };
    if ((profile.num_children ?? 0) === 0) return { eligible: false, reason: i18n.t('portal.leave.eligibilityChildren') };
  }

  if (name.includes('marriage')) {
    if (profile.marital_status === 'married') return { eligible: false, reason: i18n.t('portal.leave.eligibilityMarried') };
  }

  return { eligible: true };
}

export const canCancelLeave = (request: LeaveRequest) => ['pending', 'approved', 'rejected'].includes(request.status);
export const canDeleteLeave = (request: LeaveRequest) => request.status === 'cancelled';
