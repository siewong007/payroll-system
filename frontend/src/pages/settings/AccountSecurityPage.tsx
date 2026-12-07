import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, BellRing, Trash2 } from 'lucide-react';
import { listPushDevices, revokePushDevice } from '@/api/notifications';
import { formatDateTime } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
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

function formatPushUserAgent(ua: string | null, fallback: string): string {
  if (!ua || !ua.trim()) return fallback;
  return ua.length > 90 ? `${ua.slice(0, 87)}...` : ua;
}

function PushDevicesCard() {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [removingId, setRemovingId] = useState<string | null>(null);

  const { data: devices = [], isLoading, isError, error, refetch } = useQuery({
    queryKey: ['push-devices'],
    queryFn: listPushDevices,
  });

  const revokeM = useMutation({
    mutationFn: revokePushDevice,
    onMutate: (id) => setRemovingId(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['push-devices'] });
      toast.success(t('settings.pushDevices.removed'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
    onSettled: () => setRemovingId(null),
  });

  return (
    <div className="card p-5 space-y-3">
      <div className="flex items-start gap-3">
        <div className="w-9 h-9 rounded-xl bg-[var(--accent-soft)] text-[var(--accent-1)] flex items-center justify-center shrink-0">
          <BellRing className="w-4 h-4" aria-hidden="true" />
        </div>
        <div className="min-w-0 flex-1">
          <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100">
            {t('settings.pushDevices.title')}
          </h3>
          <p className="text-xs text-gray-600 dark:text-slate-400 mt-0.5">
            {t('settings.pushDevices.subtitle')}
          </p>
        </div>
      </div>

      {isLoading ? (
        <p className="text-xs text-gray-500 dark:text-slate-400">{t('common.loading')}</p>
      ) : isError ? (
        <div className="flex items-center justify-between gap-2 text-xs text-red-600 dark:text-red-400">
          <span className="inline-flex items-center gap-1.5">
            <AlertTriangle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
            {getErrorMessage(error, t('common.error'))}
          </span>
          <button type="button" onClick={() => void refetch()} className="btn-secondary min-h-11 sm:min-h-8 sm:!px-2.5 sm:!py-1 sm:!text-xs">
            {t('common.retry')}
          </button>
        </div>
      ) : devices.length === 0 ? (
        <p className="text-xs text-[var(--muted-foreground)]">{t('settings.pushDevices.empty')}</p>
      ) : (
        <ul className="divide-y divide-[var(--border)] border border-[var(--border)] rounded-xl overflow-hidden">
          {devices.map((device) => (
            <li key={device.id} className="flex items-center justify-between gap-3 px-3.5 py-2.5 bg-[var(--card)] festive-surface">
              <div className="min-w-0">
                <p className="text-xs font-medium text-gray-900 dark:text-slate-100 break-words">
                  {formatPushUserAgent(device.user_agent, t('settings.pushDevices.unknownBrowser'))}
                </p>
                <div className="flex flex-wrap items-center gap-2 mt-0.5 text-[11px] text-gray-500 dark:text-slate-400">
                  <span>{t('settings.pushDevices.lastSeen', { date: formatDateTime(device.last_seen_at) })}</span>
                  {device.failure_count > 0 && (
                    <span className="px-1.5 py-0.5 rounded bg-amber-50 dark:bg-amber-500/15 text-amber-700 dark:text-amber-300 font-medium">
                      {t('settings.pushDevices.failures', { count: device.failure_count })}
                    </span>
                  )}
                </div>
              </div>
              <button
                type="button"
                disabled={removingId === device.id && revokeM.isPending}
                onClick={() => revokeM.mutate(device.id)}
                className="min-h-11 sm:min-h-8 px-2.5 py-1 rounded-lg text-xs font-medium text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 inline-flex items-center gap-1 shrink-0 disabled:opacity-50"
              >
                <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                {t('settings.pushDevices.remove')}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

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
          className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-[var(--surface-subtle)] border border-[var(--border)]"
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
                    : 'text-[var(--muted-foreground)] hover:text-[var(--foreground)]'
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
            <div className="space-y-4">
              <NotificationActivationCard />
              <PushDevicesCard />
            </div>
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
