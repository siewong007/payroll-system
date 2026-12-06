import { Link } from 'react-router';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, CheckCircle2, FileWarning, UserCheck } from 'lucide-react';
import { getHrComplianceAlerts } from '@/api/dashboard';
import { useAuth } from '@/context/AuthContext';
import { userCan } from '@/hooks/usePermissions';
import { formatDate } from '@/lib/format';
import { ROUTES } from '@/lib/routes';
import { EmptyState } from '@/components/ui/EmptyState';
import { Skeleton } from '@/components/ui/Skeleton';

export function HrComplianceAlertsCard() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const canViewDocuments = userCan(user, 'view_documents');

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['dashboard-hr-alerts'],
    queryFn: () => getHrComplianceAlerts(),
  });

  if (isLoading) {
    return (
      <section className="card space-y-3" aria-label={t('ux.dashboard.compliance.title')}>
        <Skeleton className="h-5 w-48" />
        <Skeleton className="h-14 w-full rounded-lg" />
      </section>
    );
  }

  if (isError || !data) {
    return (
      <section className="card" aria-label={t('ux.dashboard.compliance.title')}>
        <EmptyState
          compact
          icon={AlertTriangle}
          title={t('common.loadFailed')}
          action={
            <button type="button" onClick={() => refetch()} className="btn-secondary">
              {t('common.retry')}
            </button>
          }
        />
      </section>
    );
  }

  const totalAlerts = data.ending_probations.length + data.expiring_documents.length;
  const probationDays = data.probation_window_days ?? data.window_days;
  const expiryDays = data.expiry_window_days ?? data.window_days;

  return (
    <section className="card space-y-4" aria-labelledby="compliance-alerts-heading">
      <div className="section-header justify-between !mb-0">
        <div className="min-w-0">
          <h2 id="compliance-alerts-heading" className="section-title">
            {t('ux.dashboard.compliance.title')}
          </h2>
          <p className="text-xs text-[var(--muted-foreground)] mt-0.5">
            {t('ux.dashboard.compliance.subtitleWindows', {
              probationDays,
              expiryDays,
              defaultValue: t('ux.dashboard.compliance.subtitle', { days: probationDays }),
            })}
          </p>
        </div>
        {totalAlerts === 0 && (
          <span className="badge badge-approved gap-1">
            <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
            {t('ux.dashboard.compliance.allClear')}
          </span>
        )}
      </div>

      {totalAlerts > 0 && (
        <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-1 gap-4">
          {/* Probation reviews */}
          <div className="space-y-2 min-w-0">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--muted-foreground)]">
                <UserCheck className="w-3.5 h-3.5 text-[var(--accent-1)]" aria-hidden="true" />
                {t('ux.dashboard.compliance.probationsTitle', {
                  count: data.ending_probations.length,
                })}
              </div>
              {data.ending_probations.length > 5 && (
                <Link
                  to={ROUTES.EMPLOYEES}
                  className="text-xs font-medium text-[var(--accent-1)] hover:underline rounded px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  {t('nav.employees')}
                </Link>
              )}
            </div>
            {data.ending_probations.length === 0 ? (
              <p className="text-xs text-[var(--muted-foreground)]">
                {t('ux.dashboard.compliance.noProbations')}
              </p>
            ) : (
              <ul className="divide-y divide-[var(--border)] rounded-lg border border-[var(--border)] overflow-hidden">
                {data.ending_probations.slice(0, 5).map((p) => (
                  <li key={p.employee_id}>
                    <Link
                      to={`/employees/${p.employee_id}`}
                      className="flex items-center justify-between gap-3 min-h-11 sm:min-h-0 px-3 py-2 text-xs hover:bg-[var(--surface-subtle)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ring)]"
                    >
                      <div className="min-w-0">
                        <p className="font-medium text-[var(--foreground)] truncate">
                          {p.full_name} (<span className="tabular-nums">{p.employee_number}</span>)
                        </p>
                        <p className="text-[var(--muted-foreground)] truncate tabular-nums">
                          {formatDate(p.probation_end)}
                        </p>
                      </div>
                      <span
                        className={`badge shrink-0 tabular-nums ${
                          p.days_remaining < 0 ? 'badge-rejected' : 'badge-pending'
                        }`}
                      >
                        {p.days_remaining < 0
                          ? t('ux.dashboard.compliance.overdueDays', {
                              days: Math.abs(p.days_remaining),
                            })
                          : t('ux.dashboard.compliance.inDays', { days: p.days_remaining })}
                      </span>
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </div>

          {/* Expiring documents */}
          {canViewDocuments && (
            <div className="space-y-2 min-w-0">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--muted-foreground)]">
                  <FileWarning className="w-3.5 h-3.5 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                  {t('ux.dashboard.compliance.documentsTitle', {
                    count: data.expiring_documents.length,
                  })}
                </div>
                {data.expiring_documents.length > 5 && (
                  <Link
                    to={ROUTES.DOCUMENTS}
                    className="text-xs font-medium text-[var(--accent-1)] hover:underline rounded px-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    {t('nav.documents')}
                  </Link>
                )}
              </div>
              {data.expiring_documents.length === 0 ? (
                <p className="text-xs text-[var(--muted-foreground)]">
                  {t('ux.dashboard.compliance.noDocuments')}
                </p>
              ) : (
                <ul className="divide-y divide-[var(--border)] rounded-lg border border-[var(--border)] overflow-hidden">
                  {data.expiring_documents.slice(0, 5).map((d) => (
                    <li key={d.id}>
                      <Link
                        to="/documents"
                        className="flex items-center justify-between gap-3 min-h-11 sm:min-h-0 px-3 py-2 text-xs hover:bg-[var(--surface-subtle)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ring)]"
                      >
                        <div className="min-w-0">
                          <p className="font-medium text-[var(--foreground)] truncate">
                            {d.title}
                          </p>
                          <p className="text-[var(--muted-foreground)] truncate tabular-nums">
                            {d.employee_name ?? d.category ?? '—'} · {formatDate(d.expiry_date)}
                          </p>
                        </div>
                        <span
                          className={`badge inline-flex items-center gap-1 shrink-0 tabular-nums ${
                            d.days_remaining < 0 ? 'badge-rejected' : 'badge-pending'
                          }`}
                        >
                          {d.days_remaining < 0 && <AlertTriangle className="w-3 h-3" aria-hidden="true" />}
                          {d.days_remaining < 0
                            ? t('ux.dashboard.compliance.overdueDays', {
                                days: Math.abs(d.days_remaining),
                              })
                            : t('ux.dashboard.compliance.inDays', { days: d.days_remaining })}
                        </span>
                      </Link>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
