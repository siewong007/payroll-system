import type { TFunction } from 'i18next';
import i18n from '@/i18n';
import type { Notification } from '@/api/notifications';

export function formatNotification(
  n: Pick<Notification, 'title' | 'message' | 'template_key' | 'params_json'>,
  t: TFunction,
): { title: string; message: string } {
  const key = n.template_key?.trim();
  if (!key) {
    return { title: n.title, message: n.message };
  }
  const params = n.params_json ?? {};
  const titleKey = `notifications.templates.${key}.title`;
  const msgKey = `notifications.templates.${key}.message`;
  const hasTitle = i18n.exists(titleKey);
  const hasMsg = i18n.exists(msgKey);
  const localizedTitle = hasTitle ? t(titleKey, { ...params, defaultValue: n.title }) : n.title;
  const localizedMsg = hasMsg ? t(msgKey, { ...params, defaultValue: n.message }) : n.message;
  return {
    title: localizedTitle || n.title,
    message: localizedMsg || n.message,
  };
}

export function notificationTarget(
  n: Notification,
  canOpenApprovals: boolean,
  hasEmployee: boolean,
  canViewPayroll = false,
): string | null {
  const nType = (n.notification_type || '').toLowerCase();
  if (canOpenApprovals) {
    if (nType === 'leave_submitted') return '/approvals?tab=leave';
    if (nType === 'claim_submitted') return '/approvals?tab=claims';
    if (nType === 'overtime_submitted') return '/approvals?tab=overtime';
    if (
      nType === 'salary_change_pending' ||
      nType === 'salary_change_approved' ||
      nType === 'salary_change_rejected' ||
      nType === 'profile_change_requested' ||
      nType === 'approval_delegated'
    ) {
      return '/approvals';
    }
    if (nType === 'shift_swap_pending_approval') return '/attendance?tab=shifts';
    if (nType.startsWith('compliance_probation_')) return '/employees';
    if (nType.startsWith('compliance_document_')) return '/documents';
  }
  if (
    canViewPayroll &&
    (nType === 'payroll_submitted' ||
      nType === 'payroll_approved' ||
      nType === 'payroll_returned' ||
      nType === 'payroll_reversed')
  ) {
    return '/payroll';
  }
  if (!hasEmployee) return null;
  if (
    nType === 'shift_published' ||
    nType === 'shift_swap_requested' ||
    nType === 'shift_swap_peer_accepted' ||
    nType === 'shift_swap_approved' ||
    nType === 'shift_swap_rejected'
  ) {
    return '/portal/shifts';
  }
  if (nType === 'profile_change_approved' || nType === 'profile_change_rejected') {
    return '/portal/profile';
  }
  if (nType === 'device_approved' || nType === 'device_revoked') return '/portal/attendance';
  const kind = (n.entity_type || n.notification_type || '').toLowerCase();
  if (kind.includes('shift')) return '/portal/shifts';
  if (kind.includes('leave')) return '/portal/leave';
  if (kind.includes('claim') || kind.includes('expense')) return '/portal/claims';
  if (kind.includes('overtime') || kind.includes('ot_')) return '/portal/overtime';
  if (kind.includes('payroll') || kind.includes('payslip')) return '/portal/payslips';
  if (kind.includes('attendance') || kind.includes('device')) return '/portal/attendance';
  if (kind.includes('employee_change')) return '/portal/profile';
  return null;
}
