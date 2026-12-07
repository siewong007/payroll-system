import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Link, Outlet, Navigate, useLocation, useNavigate } from 'react-router';
import { useQuery } from '@tanstack/react-query';
import {
  Bell,
  Calculator,
  Download,
  FilePlus2,
  Keyboard,
  MailPlus,
  Menu,
  Plus,
  Search,
  Shield,
  SlidersHorizontal,
  Smartphone,
  UserPlus,
} from 'lucide-react';
import { useAuth } from '@/context/AuthContext';
import { usePwa } from '@/context/PwaContext';
import { useTranslation } from 'react-i18next';
import { useDocumentTitle } from '@/hooks/useDocumentTitle';
import { useGlobalShortcuts } from '@/hooks/useGlobalShortcuts';
import { useNotificationStream, isNotificationStreamLive } from '@/hooks/useNotificationStream';
import { userCan } from '@/hooks/usePermissions';
import { getNotificationCount } from '@/api/notifications';
import { Sidebar } from './Sidebar';
import { CompanySwitcher } from './CompanySwitcher';
import { NotificationPopover } from './NotificationPopover';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { PageTransition } from '@/components/ui/PageTransition';
import { KeyboardShortcutsModal } from '@/components/ui/KeyboardShortcutsModal';
import { PwaInstallBanner } from '@/components/pwa/PwaInstallBanner';
import { AppearanceSwitcher } from '@/components/ui/AppearanceSwitcher';
import { FestiveThemeSwitcher } from '@/components/ui/FestiveThemeSwitcher';
import { LanguageSwitcher } from '@/components/ui/LanguageSwitcher';
import { openCommandPalette } from '@/lib/commandPalette';
import { recordRecentPage } from '@/lib/recentPages';
import { canUseAdminConsole, hasAnyRole } from '@/lib/roles';
import { ROUTES } from '@/lib/routes';
import { openShortcutsModal, searchShortcutLabel } from '@/lib/shortcuts';

export function AppLayout() {
  const { user, isAuthenticated, isLoading } = useAuth();
  const {
    canPromptInstall,
    canShowInstallGuide,
    notificationStatus,
    notificationBusy,
    triggerInstall,
    enableNotifications,
  } = usePwa();
  const { t } = useTranslation();
  const location = useLocation();
  const navigate = useNavigate();
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [prefsOpen, setPrefsOpen] = useState(false);
  const [quickCreateOpen, setQuickCreateOpen] = useState(false);
  const prefsRef = useRef<HTMLDivElement>(null);
  const quickCreateRef = useRef<HTMLDivElement>(null);
  const mainRef = useRef<HTMLElement>(null);
  const closeSidebar = useCallback(() => setSidebarOpen(false), []);

  const { data: notifCount } = useQuery({
    queryKey: ['notification-count'],
    queryFn: getNotificationCount,
    staleTime: 25_000,
    refetchInterval: () => (isNotificationStreamLive() ? 300_000 : 60_000),
    enabled: isAuthenticated && Boolean(user?.company_id) && !user?.must_change_password,
  });
  const unreadCount = notifCount?.unread ?? 0;
  const hasPwaAction =
    canShowInstallGuide ||
    notificationStatus === 'default' ||
    notificationStatus === 'ios-install-required';

  useDocumentTitle(unreadCount);
  useGlobalShortcuts(Boolean(isAuthenticated && user && canUseAdminConsole(user) && !user.must_change_password));
  useNotificationStream({
    enabled: Boolean(isAuthenticated && user?.company_id && !user?.must_change_password),
    userId: user?.id,
    companyId: user?.company_id,
  });

  const quickCreateItems = useMemo(() => {
    if (!user?.company_id) return [];
    const notSuperAdmin = !hasAnyRole(user, ['super_admin']);
    const items: { id: string; label: string; href: string; icon: typeof UserPlus }[] = [];
    if (notSuperAdmin && userCan(user, 'manage_employees')) {
      items.push({ id: 'employee', label: t('ux.quickCreate.addEmployee'), href: ROUTES.EMPLOYEES_NEW, icon: UserPlus });
    }
    if (userCan(user, 'manage_payroll_draft')) {
      items.push({ id: 'payroll', label: t('ux.quickCreate.processPayroll'), href: ROUTES.PAYROLL_PROCESS, icon: Calculator });
    }
    if (notSuperAdmin && userCan(user, 'manage_documents')) {
      items.push({ id: 'document', label: t('ux.quickCreate.uploadDocument'), href: ROUTES.DOCUMENTS, icon: FilePlus2 });
    }
    if (notSuperAdmin && userCan(user, 'send_letters')) {
      items.push({ id: 'letter', label: t('ux.quickCreate.composeLetter'), href: ROUTES.LETTERS, icon: MailPlus });
    }
    return items;
  }, [t, user]);

  useEffect(() => {
    mainRef.current?.scrollTo?.({ top: 0 });
    if (isAuthenticated && user && canUseAdminConsole(user) && !user.must_change_password) {
      recordRecentPage(location.pathname);
    }
  }, [isAuthenticated, location.pathname, user]);

  // Sync shell accent class to <html> so portaled modals, ConfirmDialog, and
  // CommandPalette inherit --accent-1/--ring in both light and dark modes.
  useEffect(() => {
    const root = document.documentElement;
    root.classList.add('theme-admin');
    root.classList.remove('theme-portal');
    return () => {
      root.classList.remove('theme-admin');
    };
  }, []);

  useEffect(() => {
    if (!prefsOpen && !quickCreateOpen) return;
    const handleMouseDown = (e: MouseEvent) => {
      if (prefsRef.current && !prefsRef.current.contains(e.target as Node)) {
        setPrefsOpen(false);
      }
      if (quickCreateRef.current && !quickCreateRef.current.contains(e.target as Node)) {
        setQuickCreateOpen(false);
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setPrefsOpen(false);
        setQuickCreateOpen(false);
      }
    };
    document.addEventListener('mousedown', handleMouseDown);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('mousedown', handleMouseDown);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [prefsOpen, quickCreateOpen]);

  if (isLoading) {
    return (
      <div className="theme-admin festive-shell relative z-[1] flex items-center justify-center min-h-screen bg-[var(--background)]">
        <div className="spinner" />
      </div>
    );
  }

  if (!isAuthenticated) {
    return <Navigate to="/login" replace />;
  }

  if (user?.must_change_password) {
    return <Navigate to="/change-password" replace />;
  }

  if (user && !canUseAdminConsole(user)) {
    return <Navigate to="/portal" replace />;
  }

  const onNotificationsRoute = location.pathname === ROUTES.NOTIFICATIONS;

  return (
    <div className="theme-admin festive-shell relative z-[1] isolate flex h-[100dvh] overflow-hidden bg-[var(--background)]">
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-md focus:bg-[var(--primary-bg)] focus:px-4 focus:py-2 focus:text-sm focus:font-medium focus:text-[var(--primary-fg)] focus:shadow-md"
      >
        {t('a11y.skipToContent')}
      </a>

      <Sidebar open={sidebarOpen} onClose={closeSidebar} />

      <div className="flex-1 flex flex-col min-w-0">
        {/* Clean flat top bar */}
        <header className="safe-area-top sticky top-0 z-30 shrink-0 bg-[var(--card)] festive-chrome border-b border-[var(--border)]">
          <div className="flex items-center gap-2 sm:gap-3 h-12 px-4 md:px-6">
            <button
              type="button"
              onClick={() => setSidebarOpen(true)}
              aria-label={t('a11y.openMenu')}
              className="md:hidden min-h-11 min-w-11 inline-flex items-center justify-center -ml-2 text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)] rounded-md transition-all-fast shrink-0"
            >
              <Menu className="w-5 h-5" />
            </button>
            <BrandLogo variant="icon-auto" priority className="sm:hidden h-6 w-6 shrink-0" />
            <BrandLogo variant="lockup-auto" priority className="hidden sm:block md:hidden h-6 w-auto shrink-0" />
            <div className="md:hidden flex-1 min-w-0 sm:max-w-[16rem]">
              <CompanySwitcher variant="header" />
            </div>
            <span className="hidden md:inline-flex items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] font-medium text-[var(--muted-foreground)]">
              {t('nav.adminConsoleBadge')}
            </span>

            <div className="ml-auto flex items-center gap-1 sm:gap-1.5">
              {quickCreateItems.length > 0 && (
                <div ref={quickCreateRef} className="hidden md:block relative">
                  <button
                    type="button"
                    onClick={() => setQuickCreateOpen((prev) => !prev)}
                    aria-expanded={quickCreateOpen}
                    aria-haspopup="menu"
                    aria-label={t('ux.quickCreate.label')}
                    title={t('ux.quickCreate.label')}
                    className={`h-8 w-8 inline-flex items-center justify-center rounded-md border transition-all-fast ${
                      quickCreateOpen
                        ? 'bg-[var(--surface-subtle)] text-[var(--foreground)] border-[var(--border-strong)]'
                        : 'border-[var(--border)] bg-[var(--card)] text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:border-[var(--border-strong)]'
                    }`}
                  >
                    <Plus className="w-4 h-4" aria-hidden="true" />
                  </button>
                  {quickCreateOpen && (
                    <div
                      role="menu"
                      aria-label={t('ux.quickCreate.label')}
                      className="animate-drop-in absolute right-0 mt-1.5 w-52 rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-40 py-1 overflow-hidden"
                    >
                      <p className="px-3 py-1 text-[10px] font-medium uppercase tracking-[0.06em] text-[var(--subtle-foreground)]">
                        {t('ux.quickCreate.label')}
                      </p>
                      {quickCreateItems.map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setQuickCreateOpen(false);
                            navigate(item.href);
                          }}
                          className="flex items-center gap-2.5 w-full px-3 py-2 text-[13px] text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] transition-colors text-left"
                        >
                          <item.icon className="w-4 h-4 shrink-0 text-[var(--accent-1)]" aria-hidden="true" />
                          <span className="truncate">{item.label}</span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}

              <button
                type="button"
                onClick={openCommandPalette}
                aria-label={t('nav.quickSearch')}
                className="min-h-11 min-w-11 md:min-h-8 md:h-8 md:w-52 lg:w-60 inline-flex items-center justify-center md:justify-between md:px-2.5 rounded-md text-xs text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)] md:border md:border-[var(--border)] md:bg-[var(--surface-subtle)] md:hover:border-[var(--border-strong)] transition-all-fast"
              >
                <span className="inline-flex items-center gap-2 min-w-0">
                  <Search className="w-4 h-4 md:w-3.5 md:h-3.5 shrink-0" aria-hidden="true" />
                  <span className="hidden md:inline truncate">{t('nav.quickSearch')}</span>
                </span>
                <kbd className="hidden md:inline-flex rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--subtle-foreground)] shrink-0">
                  {searchShortcutLabel()}
                </kbd>
              </button>

              {Boolean(user?.company_id) && (
                <NotificationPopover
                  notificationsHref={ROUTES.NOTIFICATIONS}
                  unreadCount={unreadCount}
                  isOnNotificationsRoute={onNotificationsRoute}
                />
              )}

              <div ref={prefsRef} className="relative">
                <button
                  type="button"
                  onClick={() => setPrefsOpen((prev) => !prev)}
                  aria-expanded={prefsOpen}
                  aria-haspopup="true"
                  aria-label={t('nav.preferences')}
                  title={t('nav.preferences')}
                  className={`relative min-h-11 min-w-11 md:min-h-8 md:min-w-8 md:h-8 md:w-8 inline-flex items-center justify-center rounded-md transition-all-fast ${
                    prefsOpen
                      ? 'bg-[var(--surface-subtle)] text-[var(--foreground)] border border-[var(--border)]'
                      : 'text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)]'
                  }`}
                >
                  <SlidersHorizontal className="w-4 h-4" aria-hidden="true" />
                  {hasPwaAction && (
                    <span
                      className="absolute top-2 right-2 md:top-1 md:right-1 h-1.5 w-1.5 rounded-full bg-[var(--accent-1)]"
                      aria-hidden="true"
                    />
                  )}
                </button>

                {prefsOpen && (
                  <div className="animate-drop-in absolute right-0 mt-1.5 w-[min(18.5rem,calc(100vw-2rem))] rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-md z-40 py-1 overflow-hidden">
                    <div className="space-y-2.5 px-3.5 py-2.5 border-b border-[var(--border)]">
                      <AppearanceSwitcher />
                      <FestiveThemeSwitcher variant="panel" />
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-xs font-medium text-[var(--muted-foreground)]">
                          {t('language.label')}
                        </span>
                        <LanguageSwitcher />
                      </div>
                    </div>
                    {hasPwaAction && (
                      <div className="border-b border-[var(--border)] py-1">
                        {canShowInstallGuide && (
                          <button
                            type="button"
                            onClick={() => {
                              setPrefsOpen(false);
                              void triggerInstall();
                            }}
                            className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] transition-all-fast"
                          >
                            {canPromptInstall ? (
                              <Download className="w-4 h-4 shrink-0" aria-hidden="true" />
                            ) : (
                              <Smartphone className="w-4 h-4 shrink-0" aria-hidden="true" />
                            )}
                            <span className="truncate">
                              {canPromptInstall
                                ? t('pwa.actions.installApp')
                                : t('pwa.actions.addToHomeScreen')}
                            </span>
                          </button>
                        )}
                        {(notificationStatus === 'default' ||
                          notificationStatus === 'ios-install-required') && (
                          <button
                            type="button"
                            disabled={notificationBusy}
                            onClick={() => {
                              setPrefsOpen(false);
                              void enableNotifications();
                            }}
                            className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] transition-all-fast disabled:opacity-50"
                          >
                            <Bell className="w-4 h-4 shrink-0" aria-hidden="true" />
                            <span className="truncate">{t('pwa.actions.allowNotifications')}</span>
                          </button>
                        )}
                      </div>
                    )}
                    <button
                      type="button"
                      onClick={() => {
                        setPrefsOpen(false);
                        openShortcutsModal();
                      }}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2 text-[13px] text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] transition-all-fast"
                    >
                      <Keyboard className="w-4 h-4 shrink-0" aria-hidden="true" />
                      <span>{t('ux.shortcuts.title')}</span>
                    </button>
                    <Link
                      to={ROUTES.ACCOUNT}
                      onClick={() => setPrefsOpen(false)}
                      className="flex items-center gap-2.5 w-full min-h-11 sm:min-h-9 px-3.5 py-2.5 text-[13px] text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] transition-all-fast"
                    >
                      <Shield className="w-4 h-4 shrink-0" aria-hidden="true" />
                      <span>{t('nav.accountSecurity')}</span>
                    </Link>
                  </div>
                )}
              </div>
            </div>
          </div>
        </header>

        <main ref={mainRef} id="main-content" tabIndex={-1} className="flex-1 overflow-auto focus:outline-none">
          <div className="max-w-[1360px] mx-auto px-4 py-4 pb-[max(1rem,env(safe-area-inset-bottom))] md:px-6 md:py-5">
            <PwaInstallBanner />
            <PageTransition>
              <Outlet />
            </PageTransition>
            <footer className="no-print mt-8 pt-4 border-t border-[var(--border)] flex flex-wrap items-center justify-center gap-3 text-xs text-[var(--subtle-foreground)]">
              <Link to={ROUTES.TERMS} className="hover:text-[var(--foreground)] transition-colors">
                {t('legal.links.terms')}
              </Link>
              <span aria-hidden="true">·</span>
              <Link
                to={ROUTES.PRIVACY}
                className="hover:text-[var(--foreground)] transition-colors"
              >
                {t('legal.links.privacy')}
              </Link>
              <span aria-hidden="true">·</span>
              <Link
                to={ROUTES.COMPLIANCE}
                className="hover:text-[var(--foreground)] transition-colors"
              >
                {t('legal.links.compliance')}
              </Link>
            </footer>
          </div>
        </main>
      </div>
      <KeyboardShortcutsModal />
    </div>
  );
}
