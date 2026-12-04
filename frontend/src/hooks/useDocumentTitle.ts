import { useEffect } from 'react';
import { useLocation } from 'react-router';
import { useTranslation } from 'react-i18next';
import { ROUTES } from '@/lib/routes';

const ROUTE_TITLE_KEYS: ReadonlyArray<{ prefix: string; exact?: boolean; labelKey: string }> = [
  { prefix: ROUTES.LOGIN, exact: true, labelKey: 'auth.signIn' },
  { prefix: ROUTES.FORGOT_PASSWORD, exact: true, labelKey: 'auth.forgotPassword' },
  { prefix: ROUTES.RESET_PASSWORD, exact: true, labelKey: 'auth.resetTitle' },
  { prefix: ROUTES.CHANGE_PASSWORD, exact: true, labelKey: 'auth.changePassword' },
  { prefix: ROUTES.OAUTH2_CALLBACK, exact: true, labelKey: 'auth.signIn' },
  { prefix: ROUTES.OAUTH2_LINK, exact: true, labelKey: 'auth.signIn' },
  { prefix: ROUTES.TERMS, exact: true, labelKey: 'legal.links.terms' },
  { prefix: ROUTES.PRIVACY, exact: true, labelKey: 'legal.links.privacy' },
  { prefix: ROUTES.COMPLIANCE, exact: true, labelKey: 'legal.links.compliance' },
  { prefix: ROUTES.HELP, labelKey: 'help.title' },
  { prefix: ROUTES.APP_HELP, labelKey: 'help.title' },
  { prefix: ROUTES.PORTAL_HELP, labelKey: 'help.title' },
  { prefix: ROUTES.ATTENDANCE_SCAN, labelKey: 'nav.attendance' },
  { prefix: ROUTES.KIOSK, labelKey: 'nav.attendance' },
  { prefix: ROUTES.DASHBOARD, labelKey: 'nav.dashboard' },
  { prefix: ROUTES.COMPANY, exact: true, labelKey: 'nav.company' },
  { prefix: ROUTES.EMPLOYEES_NEW, exact: true, labelKey: 'employees.add' },
  { prefix: ROUTES.EMPLOYEES_IMPORT, exact: true, labelKey: 'common.import' },
  { prefix: ROUTES.EMPLOYEES, labelKey: 'nav.employees' },
  { prefix: ROUTES.PAYROLL_PROCESS, exact: true, labelKey: 'ux.commandPalette.processPayroll' },
  { prefix: ROUTES.PAYROLL, labelKey: 'nav.payroll' },
  { prefix: ROUTES.TEAMS, labelKey: 'nav.teams' },
  { prefix: ROUTES.MERIT, labelKey: 'nav.merit' },
  { prefix: ROUTES.CALENDAR, labelKey: 'nav.calendar' },
  { prefix: ROUTES.ATTENDANCE, labelKey: 'nav.attendance' },
  { prefix: ROUTES.APPROVALS, labelKey: 'nav.approvals' },
  { prefix: ROUTES.REPORTS, labelKey: 'nav.reports' },
  { prefix: ROUTES.DOCUMENTS, labelKey: 'nav.documents' },
  { prefix: ROUTES.LETTERS, labelKey: 'nav.letters' },
  { prefix: ROUTES.SETTINGS, labelKey: 'nav.settings' },
  { prefix: ROUTES.ACCOUNT, labelKey: 'nav.accountSecurity' },
  { prefix: ROUTES.COMPANIES, labelKey: 'nav.companies' },
  { prefix: ROUTES.USERS, labelKey: 'nav.users' },
  { prefix: ROUTES.ROLES, labelKey: 'nav.roles' },
  { prefix: ROUTES.USER_GROUPS, labelKey: 'nav.userGroups' },
  { prefix: ROUTES.ADMIN_ATTENDANCE_SETTINGS, labelKey: 'nav.attendanceSettings' },
  { prefix: ROUTES.ADMIN_PLATFORM, labelKey: 'nav.platformSettings' },
  { prefix: ROUTES.AUDIT_TRAIL, labelKey: 'nav.auditTrail' },
  { prefix: ROUTES.BACKUP, labelKey: 'nav.backup' },
  { prefix: ROUTES.NOTIFICATIONS, labelKey: 'nav.portal.notifications' },
  { prefix: ROUTES.MY_ATTENDANCE, labelKey: 'nav.myAttendance' },
  { prefix: ROUTES.PORTAL_PROFILE, labelKey: 'nav.portal.profile' },
  { prefix: ROUTES.PORTAL_PAYSLIPS, labelKey: 'nav.portal.payslips' },
  { prefix: ROUTES.PORTAL_LEAVE, labelKey: 'nav.portal.leave' },
  { prefix: ROUTES.PORTAL_ATTENDANCE, labelKey: 'nav.portal.attendance' },
  { prefix: ROUTES.PORTAL_CLAIMS, labelKey: 'nav.portal.claims' },
  { prefix: ROUTES.PORTAL_OVERTIME, labelKey: 'nav.portal.overtime' },
  { prefix: ROUTES.PORTAL_TEAM_CALENDAR, labelKey: 'nav.portal.teamCalendar' },
  { prefix: ROUTES.PORTAL_NOTIFICATIONS, labelKey: 'nav.portal.notifications' },
];

export function matchRouteLabelKey(pathname: string): string | null {
  for (const entry of ROUTE_TITLE_KEYS) {
    if (entry.exact ? pathname === entry.prefix : pathname.startsWith(entry.prefix)) {
      return entry.labelKey;
    }
  }
  return null;
}

export function useDocumentTitle(unreadCount?: number): void {
  const { pathname } = useLocation();
  const { t, i18n } = useTranslation();

  useEffect(() => {
    const key = matchRouteLabelKey(pathname);
    const pageTitle = key ? t(key) : null;
    const prefix = unreadCount && unreadCount > 0 ? `(${unreadCount > 99 ? '99+' : unreadCount}) ` : '';
    document.title = pageTitle ? `${prefix}${pageTitle} — PayrollMY` : `${prefix}PayrollMY`;
  }, [i18n.language, pathname, t, unreadCount]);
}
