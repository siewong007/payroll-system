import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { PageHeader } from '@/components/ui/PageHeader';
import { ChangePasswordCard } from '@/components/security/ChangePasswordCard';
import { TwoFactorSetup } from '@/components/security/TwoFactorSetup';
import { PasskeyManagement } from '@/components/security/PasskeyManagement';
import { LinkedAccounts } from '@/components/security/LinkedAccounts';
import { SessionManagement } from '@/components/security/SessionManagement';
import { AppInstallCard } from '@/components/pwa/AppInstallCard';
import { NotificationActivationCard } from '@/components/pwa/NotificationActivationCard';
import { useMediaQuery } from '@/hooks/useMediaQuery';

type AccountTab = 'security' | 'sessions' | 'app';

/**
 * Self-service security, sessions, and device preferences for every user inside
 * `AppLayout` (including `super_admin`, `hr_manager`, `payroll_admin`, `finance`,
 * and `exec`, who cannot access company-level `/settings`).
 */
export function AccountSecurityPage() {
  const { t } = useTranslation();
  const isDesktop = useMediaQuery('(min-width: 1024px)', true);
  const [mobileTab, setMobileTab] = useState<AccountTab>('security');

  const tabs: { id: AccountTab; label: string }[] = [
    { id: 'security', label: t('settings.sections.security.label') },
    { id: 'sessions', label: t('settings.sections.sessions.label') },
    { id: 'app', label: t('settings.sections.app.label') },
  ];

  return (
    <div className="space-y-6 lg:space-y-8">
      <PageHeader
        title={t('settings.accountPage.title')}
        subtitle={t('settings.accountPage.subtitle')}
      />

      {!isDesktop && (
        <div
          role="tablist"
          aria-label={t('settings.accountPage.title')}
          className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-gray-100 dark:bg-slate-800/80"
        >
          {tabs.map((item) => {
            const active = mobileTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setMobileTab(item.id)}
                className={`min-h-11 px-2 py-2 rounded-lg text-xs font-medium transition-colors truncate focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  active
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] shadow-sm'
                    : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                }`}
              >
                {item.label}
              </button>
            );
          })}
        </div>
      )}

      {(isDesktop || mobileTab === 'app') && (
        <section aria-labelledby="account-app-heading" className="space-y-3">
          <h2
            id="account-app-heading"
            className="text-xs font-semibold uppercase tracking-widest text-gray-600 dark:text-slate-400"
          >
            {t('settings.sections.app.label')}
          </h2>
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 items-start">
            <AppInstallCard />
            <NotificationActivationCard />
          </div>
        </section>
      )}

      {(isDesktop || mobileTab === 'security') && (
        <section aria-labelledby="account-security-heading" className="space-y-3">
          <h2
            id="account-security-heading"
            className="text-xs font-semibold uppercase tracking-widest text-gray-600 dark:text-slate-400"
          >
            {t('settings.sections.security.label')}
          </h2>
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 items-start">
            <div className="space-y-6">
              <ChangePasswordCard />
              <LinkedAccounts />
            </div>
            <div className="space-y-6">
              <TwoFactorSetup />
              <PasskeyManagement />
            </div>
          </div>
        </section>
      )}

      {(isDesktop || mobileTab === 'sessions') && (
        <section aria-labelledby="account-sessions-heading" className="space-y-3">
          <h2
            id="account-sessions-heading"
            className="text-xs font-semibold uppercase tracking-widest text-gray-600 dark:text-slate-400"
          >
            {t('settings.sections.sessions.label')}
          </h2>
          <SessionManagement />
        </section>
      )}
    </div>
  );
}
