import type { Notification } from '@/api/notifications';

export function notificationTarget(
  n: Notification,
  canOpenApprovals: boolean,
  hasEmployee: boolean,
): string | null {
  const nType = (n.notification_type || '').toLowerCase();
  if (canOpenApprovals) {
    if (nType === 'leave_submitted') return '/approvals?tab=leave';
    if (nType === 'claim_submitted') return '/approvals?tab=claims';
    if (nType === 'overtime_submitted') return '/approvals?tab=overtime';
  }
  if (!hasEmployee) return null;
  const kind = (n.entity_type || n.notification_type || '').toLowerCase();
  if (kind.includes('leave')) return '/portal/leave';
  if (kind.includes('claim') || kind.includes('expense')) return '/portal/claims';
  if (kind.includes('overtime') || kind.includes('ot_')) return '/portal/overtime';
  if (kind.includes('payroll') || kind.includes('payslip')) return '/portal/payslips';
  if (kind.includes('attendance')) return '/portal/attendance';
  return null;
}
