import { Suspense, lazy, useEffect, useState, type ComponentType, type ReactNode } from 'react';
import { BrowserRouter, Navigate, Route, Routes, useLocation } from 'react-router';
import { MutationCache, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { AuthProvider } from '@/context/AuthProvider';
import { useAuth } from '@/context/AuthContext';
import { ThemeProvider } from '@/context/ThemeProvider';
import { ServerThemeSync } from '@/context/ServerThemeSync';
import { useAppearance } from '@/context/ThemeContext';
import { PwaProvider } from '@/context/PwaProvider';
import { ErrorBoundary } from '@/components/ui/ErrorBoundary';
import { ToastProvider } from '@/components/ui/Toast';
import { ConfirmProvider } from '@/components/ui/ConfirmDialog';
import { PromptProvider } from '@/components/ui/PromptDialog';
import { OfflineBanner } from '@/components/ui/OfflineBanner';
import { AppUpdatePrompt } from '@/components/pwa/AppUpdatePrompt';
import { TopProgressBar } from '@/components/ui/TopProgressBar';
import { subscribeCommandPalette } from '@/lib/commandPalette';
import { toast } from '@/lib/toast';
import { canUseAdminConsole, defaultAdminHome } from '@/lib/roles';
import { ROUTES } from '@/lib/routes';
import { getErrorMessage } from '@/lib/utils';
import { userCanAny } from '@/hooks/usePermissions';
import type { PermissionKey } from '@/api/permissions';

function lazyNamed<T extends ComponentType<Record<string, never>>>(
  loader: () => Promise<Record<string, T>>,
  exportName: string,
) {
  return lazy(async () => ({ default: (await loader())[exportName] }));
}

const AppLayout = lazyNamed(() => import('@/components/layout/AppLayout'), 'AppLayout');
const PortalLayout = lazyNamed(() => import('@/components/layout/PortalLayout'), 'PortalLayout');
const CommandPalette = lazyNamed(() => import('@/components/ui/CommandPalette'), 'CommandPalette');
const FestiveAmbientLayer = lazyNamed(() => import('@/components/ui/FestiveAmbientLayer'), 'FestiveAmbientLayer');
const ForbiddenPage = lazy(() =>
  import('@/pages/errors/ErrorPage').then((m) => ({ default: m.ForbiddenPage })),
);
const NotFoundPage = lazy(() =>
  import('@/pages/errors/ErrorPage').then((m) => ({ default: m.NotFoundPage })),
);
const Login = lazyNamed(() => import('@/pages/auth/Login'), 'Login');
const OAuth2Callback = lazyNamed(() => import('@/pages/auth/OAuth2Callback'), 'OAuth2Callback');
const OAuth2Link = lazyNamed(() => import('@/pages/auth/OAuth2Link'), 'OAuth2Link');
const ForgotPassword = lazyNamed(() => import('@/pages/auth/ForgotPassword'), 'ForgotPassword');
const ResetPassword = lazyNamed(() => import('@/pages/auth/ResetPassword'), 'ResetPassword');
const ChangePassword = lazyNamed(() => import('@/pages/auth/ChangePassword'), 'ChangePassword');
const DashboardPage = lazyNamed(() => import('@/pages/dashboard/DashboardPage'), 'DashboardPage');
const EmployeeList = lazyNamed(() => import('@/pages/employees/EmployeeList'), 'EmployeeList');
const EmployeeCreate = lazyNamed(() => import('@/pages/employees/EmployeeCreate'), 'EmployeeCreate');
const EmployeeDetail = lazyNamed(() => import('@/pages/employees/EmployeeDetail'), 'EmployeeDetail');
const EmployeeImport = lazyNamed(() => import('@/pages/employees/EmployeeImport'), 'EmployeeImport');
const PayrollList = lazyNamed(() => import('@/pages/payroll/PayrollList'), 'PayrollList');
const PayrollOverview = lazyNamed(() => import('@/pages/payroll/PayrollOverview'), 'PayrollOverview');
const PayrollProcess = lazyNamed(() => import('@/pages/payroll/PayrollProcess'), 'PayrollProcess');
const OpeningBalancesPage = lazyNamed(
  () => import('@/pages/payroll/OpeningBalancesPage'),
  'OpeningBalancesPage',
);
const PayrollSimulatorPage = lazyNamed(
  () => import('@/pages/payroll/PayrollSimulatorPage'),
  'PayrollSimulatorPage',
);
const PayrollDetail = lazyNamed(() => import('@/pages/payroll/PayrollDetail'), 'PayrollDetail');
const DocumentsPage = lazyNamed(() => import('@/pages/documents/DocumentsPage'), 'DocumentsPage');
const CompanyProfile = lazyNamed(() => import('@/pages/company/CompanyProfile'), 'CompanyProfile');
const SettingsPage = lazyNamed(() => import('@/pages/settings/SettingsPage'), 'SettingsPage');
const AccountSecurityPage = lazyNamed(
  () => import('@/pages/settings/AccountSecurityPage'),
  'AccountSecurityPage',
);
const ApprovalsPage = lazyNamed(() => import('@/pages/approvals/ApprovalsPage'), 'ApprovalsPage');
const ReportsPage = lazyNamed(() => import('@/pages/reports/ReportsPage'), 'ReportsPage');
const CalendarPage = lazyNamed(() => import('@/pages/calendar/CalendarPage'), 'CalendarPage');
const TeamsPage = lazyNamed(() => import('@/pages/teams/TeamsPage'), 'TeamsPage');
const MeritPage = lazyNamed(() => import('@/pages/merit/MeritPage'), 'MeritPage');
const CompanyManagement = lazyNamed(() => import('@/pages/admin/CompanyManagement'), 'CompanyManagement');
const UserManagement = lazyNamed(() => import('@/pages/admin/UserManagement'), 'UserManagement');
const RoleManagement = lazyNamed(() => import('@/pages/admin/RoleManagement'), 'RoleManagement');
const UserGroups = lazyNamed(() => import('@/pages/admin/UserGroups'), 'UserGroups');
const AttendanceSettings = lazyNamed(() => import('@/pages/admin/AttendanceSettings'), 'AttendanceSettings');
const PlatformSettingsPage = lazyNamed(
  () => import('@/pages/admin/PlatformSettingsPage'),
  'PlatformSettingsPage',
);
const LettersPage = lazyNamed(() => import('@/pages/letters/LettersPage'), 'LettersPage');
const BackupPage = lazyNamed(() => import('@/pages/backup/BackupPage'), 'BackupPage');
const AuditTrailPage = lazyNamed(() => import('@/pages/audit/AuditTrailPage'), 'AuditTrailPage');
const AttendancePage = lazyNamed(() => import('@/pages/attendance/AttendancePage'), 'AttendancePage');
const AttendanceKioskPublic = lazyNamed(
  () => import('@/pages/attendance/AttendanceKioskPublic'),
  'AttendanceKioskPublic',
);
const AttendanceScanPage = lazyNamed(() => import('@/pages/attendance/AttendanceScanPage'), 'AttendanceScanPage');
const MyProfile = lazyNamed(() => import('@/pages/portal/MyProfile'), 'MyProfile');
const MyPayslips = lazyNamed(() => import('@/pages/portal/MyPayslips'), 'MyPayslips');
const MyDocuments = lazyNamed(() => import('@/pages/portal/MyDocuments'), 'MyDocuments');
const Leave = lazyNamed(() => import('@/pages/portal/Leave'), 'Leave');
const Claims = lazyNamed(() => import('@/pages/portal/Claims'), 'Claims');
const Overtime = lazyNamed(() => import('@/pages/portal/Overtime'), 'Overtime');
const TeamCalendar = lazyNamed(() => import('@/pages/portal/TeamCalendar'), 'TeamCalendar');
const Notifications = lazyNamed(() => import('@/pages/portal/Notifications'), 'Notifications');
const MyAttendance = lazyNamed(() => import('@/pages/portal/MyAttendance'), 'MyAttendance');
const HelpCentre = lazy(() => import('@/pages/help/HelpCentre').then(({ HelpCentre }) => ({ default: HelpCentre })));
const LegalPage = lazyNamed(() => import('@/pages/legal/LegalPage'), 'LegalPage');

function RouteFallback() {
  return (
    <div className="relative z-[1] flex min-h-40 items-center justify-center">
      <div className="spinner" />
    </div>
  );
}

/**
 * Route guard keyed on capabilities rather than role names.
 *
 * `requires` is satisfied by holding *any* of the listed permissions. The
 * previous role-list version needed a special case to stop `exec` slipping into
 * payroll routes through a second role, and its `REPORT_ROLES` list included
 * `employee` — so a self-service account reached `/reports` and only then hit a
 * 403 from the API. Neither problem survives the move to permissions: `exec` and
 * `employee` simply hold no payroll or report permission.
 *
 * Presentation only. The API re-checks every permission on the request itself.
 */
export function PermissionGuard({
  requires,
  requiresCompany = false,
  children,
}: {
  requires?: PermissionKey | PermissionKey[];
  requiresCompany?: boolean;
  children: ReactNode;
}) {
  const { user } = useAuth();
  const location = useLocation();
  if (requires !== undefined) {
    const needed = Array.isArray(requires) ? requires : [requires];
    if (user && !userCanAny(user, needed)) {
      return <Navigate to={ROUTES.FORBIDDEN} replace state={{ from: location.pathname }} />;
    }
  }
  if (requiresCompany && user && !user.company_id) {
    return (
      <Navigate
        to={userCanAny(user, ['manage_companies']) ? ROUTES.COMPANIES : ROUTES.FORBIDDEN}
        replace
        state={{ from: location.pathname }}
      />
    );
  }
  return <>{children}</>;
}

function HomeRedirect() {
  const { user } = useAuth();
  if (user && !canUseAdminConsole(user)) {
    return <Navigate to={ROUTES.PORTAL} replace />;
  }
  return <Navigate to={defaultAdminHome(user)} replace />;
}

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      staleTime: 30_000,
      refetchOnWindowFocus: false,
    },
  },
  // Safety net: surface unhandled mutation errors globally via ToastProvider
  // while still logging to console for diagnostics.
  mutationCache: new MutationCache({
    onError: (error, _variables, _context, mutation) => {
      if (!mutation.options.onError) {
        console.error('Unhandled mutation error', error);
        toast.error(getErrorMessage(error));
      }
    },
  }),
});

/**
 * Page-level boundary, keyed on the path.
 *
 * Remounting on navigation is the whole point: without the key a single crashed
 * route would leave the user staring at the fallback for the rest of the
 * session, because the boundary has no reason to reset itself.
 */
function RouteErrorBoundary({ children }: { children: ReactNode }) {
  const location = useLocation();
  return <ErrorBoundary key={location.pathname}>{children}</ErrorBoundary>;
}

function CommandPaletteHost() {
  const { isAuthenticated } = useAuth();
  const [mounted, setMounted] = useState(false);

  useEffect(() => {
    if (!isAuthenticated || mounted) return;
    const unsub = subscribeCommandPalette(() => setMounted(true));
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setMounted(true);
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      unsub();
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [isAuthenticated, mounted]);

  if (!isAuthenticated || !mounted) return null;
  return (
    <Suspense fallback={null}>
      <CommandPalette defaultOpen />
    </Suspense>
  );
}

function FestiveAmbientHost() {
  const { resolvedFestive } = useAppearance();
  if (resolvedFestive === 'none') return null;
  return (
    <Suspense fallback={null}>
      <FestiveAmbientLayer />
    </Suspense>
  );
}

export default function App() {
  return (
    <ThemeProvider>
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <AuthProvider>
            <ToastProvider>
              <ServerThemeSync />
              <PwaProvider>
                <ConfirmProvider>
                  <PromptProvider>
                    <FestiveAmbientHost />
                    <OfflineBanner />
                    <AppUpdatePrompt />
                    <TopProgressBar />
                    <CommandPaletteHost />
                    <RouteErrorBoundary>
                    <Suspense fallback={<RouteFallback />}>
                    <Routes>
                      <Route path={ROUTES.HELP} element={<HelpCentre audience="public" />} />
                      <Route path={`${ROUTES.HELP}/:slug`} element={<HelpCentre audience="public" />} />
                      <Route path={ROUTES.LOGIN} element={<Login />} />
                      <Route path={ROUTES.OAUTH2_CALLBACK} element={<OAuth2Callback />} />
                      <Route path={ROUTES.OAUTH2_LINK} element={<OAuth2Link />} />
                      <Route path={ROUTES.FORGOT_PASSWORD} element={<ForgotPassword />} />
                      <Route path={ROUTES.RESET_PASSWORD} element={<ResetPassword />} />
                      <Route path={ROUTES.CHANGE_PASSWORD} element={<ChangePassword />} />
                      {/* The kiosk display is /kiosk#<secret> (with /kiosk/:kioskKey kept for legacy links). */}
                      <Route path={ROUTES.ATTENDANCE_SCAN} element={<AttendanceScanPage />} />
                      <Route path={ROUTES.KIOSK} element={<AttendanceKioskPublic />} />
                      <Route path={ROUTES.KIOSK_LEGACY} element={<AttendanceKioskPublic />} />
                      <Route path={ROUTES.TERMS} element={<LegalPage />} />
                      <Route path={ROUTES.PRIVACY} element={<LegalPage />} />
                      <Route path={ROUTES.COMPLIANCE} element={<LegalPage />} />
                      <Route path={ROUTES.FORBIDDEN} element={<ForbiddenPage />} />

                      <Route element={<AppLayout />}>
                        <Route path={ROUTES.APP_HELP} element={<HelpCentre audience="staff" />} />
                        <Route path={`${ROUTES.APP_HELP}/:slug`} element={<HelpCentre audience="staff" />} />
                        <Route path={ROUTES.HOME} element={<HomeRedirect />} />
                        <Route
                          path={ROUTES.DASHBOARD}
                          element={(
                            <PermissionGuard requires="view_employees" requiresCompany>
                              <DashboardPage />
                            </PermissionGuard>
                          )}
                        />
                        <Route
                          path={ROUTES.COMPANY}
                          element={(
                            <PermissionGuard requiresCompany>
                              <CompanyProfile />
                            </PermissionGuard>
                          )}
                        />
                  <Route
                    path={ROUTES.EMPLOYEES}
                    element={(
                      <PermissionGuard requires="view_employees" requiresCompany>
                        <EmployeeList />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.EMPLOYEES_NEW}
                    element={(
                      <PermissionGuard requires="manage_employees" requiresCompany>
                        <EmployeeCreate />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.EMPLOYEES_IMPORT}
                    element={(
                      <PermissionGuard requires="import_employees" requiresCompany>
                        <EmployeeImport />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.EMPLOYEE_DETAIL}
                    element={(
                      <PermissionGuard requires="view_employees" requiresCompany>
                        <EmployeeDetail />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.PAYROLL}
                    element={(
                      <PermissionGuard requires="view_payroll" requiresCompany>
                        <PayrollOverview />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.PAYROLL_RUNS}
                    element={(
                      <PermissionGuard requires="view_payroll" requiresCompany>
                        <PayrollList />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.PAYROLL_PROCESS}
                    element={(
                      <PermissionGuard requires="manage_payroll_draft" requiresCompany>
                        <PayrollProcess />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.PAYROLL_OPENING_BALANCES}
                    element={(
                      <PermissionGuard
                        requires={['view_payroll', 'manage_payroll_draft', 'approve_payroll']}
                        requiresCompany
                      >
                        <OpeningBalancesPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.PAYROLL_SIMULATOR}
                    element={(
                      <PermissionGuard requires="view_payroll" requiresCompany>
                        <PayrollSimulatorPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.PAYROLL_DETAIL}
                    element={(
                      <PermissionGuard requires="view_payroll" requiresCompany>
                        <PayrollDetail />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.DOCUMENTS}
                    element={(
                      <PermissionGuard requires="view_documents" requiresCompany>
                        <DocumentsPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.CALENDAR}
                    element={(
                      <PermissionGuard requires="view_calendar" requiresCompany>
                        <CalendarPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.TEAMS}
                    element={(
                      <PermissionGuard requires={['view_teams', 'manage_teams']} requiresCompany>
                        <TeamsPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.MERIT}
                    element={(
                      <PermissionGuard requires={['view_merit', 'manage_merit']} requiresCompany>
                        <MeritPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.APPROVALS}
                    element={(
                      <PermissionGuard requires="view_approvals" requiresCompany>
                        <ApprovalsPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.REPORTS}
                    element={(
                      <PermissionGuard requires="view_reports" requiresCompany>
                        <ReportsPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.LETTERS}
                    element={(
                      <PermissionGuard requires={['view_email_logs', 'manage_email_templates', 'send_letters']} requiresCompany>
                        <LettersPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.SETTINGS}
                    element={(
                      <PermissionGuard requires={['manage_company_settings', 'manage_payroll_draft']} requiresCompany>
                        <SettingsPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route path={ROUTES.ACCOUNT} element={<AccountSecurityPage />} />
                  <Route
                    path={ROUTES.COMPANIES}
                    element={(
                      <PermissionGuard requires="manage_companies">
                        <CompanyManagement />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.USERS}
                    element={(
                      <PermissionGuard requires="manage_users">
                        <UserManagement />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.ROLES}
                    element={(
                      <PermissionGuard requires="view_user_directory">
                        <RoleManagement />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.USER_GROUPS}
                    element={(
                      <PermissionGuard requires={['view_user_directory', 'manage_company_groups']} requiresCompany>
                        <UserGroups />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.BACKUP}
                    element={(
                      <PermissionGuard requires="manage_backups">
                        <BackupPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.AUDIT_TRAIL}
                    element={(
                      <PermissionGuard requires="view_audit_log" requiresCompany>
                        <AuditTrailPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.ATTENDANCE}
                    element={(
                      <PermissionGuard requires="view_attendance" requiresCompany>
                        <AttendancePage />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.ADMIN_ATTENDANCE_SETTINGS}
                    element={(
                      <PermissionGuard requires="manage_platform_settings">
                        <AttendanceSettings />
                      </PermissionGuard>
                    )}
                  />
                  <Route
                    path={ROUTES.ADMIN_PLATFORM}
                    element={(
                      <PermissionGuard requires="manage_platform_settings">
                        <PlatformSettingsPage />
                      </PermissionGuard>
                    )}
                  />
                  <Route path={ROUTES.MY_ATTENDANCE} element={<MyAttendance />} />
                  <Route
                    path={ROUTES.NOTIFICATIONS}
                    element={(
                      <PermissionGuard requiresCompany>
                        <Notifications />
                      </PermissionGuard>
                    )}
                  />
                </Route>

                <Route element={<PortalLayout />}>
                  <Route path={ROUTES.PORTAL_HELP} element={<HelpCentre audience="portal" />} />
                  <Route path={`${ROUTES.PORTAL_HELP}/:slug`} element={<HelpCentre audience="portal" />} />
                  <Route path={ROUTES.PORTAL} element={<Navigate to={ROUTES.PORTAL_PROFILE} replace />} />
                  <Route path={ROUTES.PORTAL_PROFILE} element={<MyProfile />} />
                  <Route path={ROUTES.PORTAL_PAYSLIPS} element={<MyPayslips />} />
                  <Route path={ROUTES.PORTAL_DOCUMENTS} element={<MyDocuments />} />
                  <Route path={ROUTES.PORTAL_SHIFTS} element={<MyAttendance />} />
                  <Route path={ROUTES.PORTAL_LEAVE} element={<Leave />} />
                  <Route path={ROUTES.PORTAL_CLAIMS} element={<Claims />} />
                  <Route path={ROUTES.PORTAL_OVERTIME} element={<Overtime />} />
                  <Route path={ROUTES.PORTAL_TEAM_CALENDAR} element={<TeamCalendar />} />
                  <Route path={ROUTES.PORTAL_NOTIFICATIONS} element={<Notifications />} />
                  <Route path={ROUTES.PORTAL_ATTENDANCE} element={<MyAttendance />} />
                </Route>

                      <Route path="*" element={<NotFoundPage />} />
                    </Routes>
                  </Suspense>
                </RouteErrorBoundary>
                  </PromptProvider>
                </ConfirmProvider>
              </PwaProvider>
            </ToastProvider>
          </AuthProvider>
        </BrowserRouter>
      </QueryClientProvider>
    </ThemeProvider>
  );
}
