import type { PermissionKey } from '@/api/permissions';
import type { Messages } from '@/i18n/locales/en';
import { ROUTES } from '@/lib/routes';

export const helpRoots = {
  public: ROUTES.HELP,
  portal: ROUTES.PORTAL_HELP,
  staff: ROUTES.APP_HELP,
};
export type HelpAudience = keyof typeof helpRoots;
export type HelpSlug = keyof Messages['help']['articles'];

interface HelpArticle {
  audience: HelpAudience;
  topic: keyof Messages['help']['topics'];
  requires?: readonly PermissionKey[];
  action?: { to: string; labelKey: string };
}

export const articles: Record<HelpSlug, HelpArticle> = {
  'reset-password': {
    audience: 'public',
    topic: 'account',
    action: { to: ROUTES.FORGOT_PASSWORD, labelKey: 'auth.forgotPasswordLink' },
  },
  'lost-second-factor': { audience: 'public', topic: 'account' },
  'check-in-and-out': {
    audience: 'portal',
    topic: 'attendance',
    action: { to: ROUTES.PORTAL_ATTENDANCE, labelKey: 'portal.myAttendance.title' },
  },
  'missed-check-out': {
    audience: 'portal',
    topic: 'attendance',
    action: { to: ROUTES.PORTAL_ATTENDANCE, labelKey: 'portal.myAttendance.title' },
  },
  'find-payslip': {
    audience: 'portal',
    topic: 'selfService',
    action: { to: ROUTES.PORTAL_PAYSLIPS, labelKey: 'nav.portal.payslips' },
  },
  'request-leave': {
    audience: 'portal',
    topic: 'selfService',
    action: { to: ROUTES.PORTAL_LEAVE, labelKey: 'portal.leave.title' },
  },
  'correct-attendance': {
    audience: 'staff',
    topic: 'attendance',
    requires: ['view_attendance', 'manage_attendance'],
    action: { to: ROUTES.ATTENDANCE, labelKey: 'attendance.page.title' },
  },
  'import-roster': {
    audience: 'staff',
    topic: 'attendance',
    requires: ['manage_work_schedules'],
    action: { to: `${ROUTES.ATTENDANCE}?tab=shifts`, labelKey: 'attendance.page.tabs.shifts' },
  },
  'review-leave': {
    audience: 'staff',
    topic: 'approvals',
    requires: ['view_approvals', 'manage_approvals'],
    action: { to: ROUTES.APPROVALS, labelKey: 'nav.approvals' },
  },
  'preview-payroll': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['manage_payroll_draft'],
    action: { to: ROUTES.PAYROLL_PROCESS, labelKey: 'payroll.process.title' },
  },
  'blocked-payroll': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['manage_payroll_draft'],
    action: { to: ROUTES.PAYROLL_PROCESS, labelKey: 'payroll.process.title' },
  },
  'opening-balances': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['manage_payroll_draft'],
    action: { to: ROUTES.PAYROLL_OPENING_BALANCES, labelKey: 'payroll.openingBalances.title' },
  },
  'statutory-governance': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['manage_platform_settings'],
    action: { to: ROUTES.ADMIN_PLATFORM, labelKey: 'platformAdmin.statutory.title' },
  },
  'attendance-payroll-staging': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['manage_payroll_draft'],
    action: { to: ROUTES.PAYROLL_PROCESS, labelKey: 'payroll.process.title' },
  },
  'offboarding-settlement': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['view_payroll'],
    action: { to: ROUTES.EMPLOYEES, labelKey: 'employees.title' },
  },
  'merit-late-assist': {
    audience: 'staff',
    topic: 'attendance',
    requires: ['manage_merit'],
    action: { to: ROUTES.MERIT, labelKey: 'merit.title' },
  },
  'off-cycle-payroll': {
    audience: 'staff',
    topic: 'payroll',
    requires: ['manage_payroll_draft'],
    action: { to: ROUTES.PAYROLL_PROCESS, labelKey: 'payroll.process.title' },
  },
  'multi-level-approvals': {
    audience: 'staff',
    topic: 'approvals',
    requires: ['view_approvals'],
    action: { to: ROUTES.APPROVALS, labelKey: 'approvals.title' },
  },
  'shift-swaps-and-breaks': {
    audience: 'portal',
    topic: 'attendance',
    action: { to: ROUTES.PORTAL_ATTENDANCE, labelKey: 'portal.myAttendance.title' },
  },
  'company-user-groups': {
    audience: 'staff',
    topic: 'account',
    requires: ['manage_company_groups'],
    action: { to: ROUTES.USER_GROUPS, labelKey: 'nav.userGroups' },
  },
};

export const articleSlugs = Object.keys(articles) as HelpSlug[];

export function helpPath(slug: HelpSlug) {
  return `${helpRoots[articles[slug].audience]}/${slug}`;
}
