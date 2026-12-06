import { Link } from 'react-router';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, CheckCircle2, FileWarning, UserCheck } from 'lucide-react';
import { getHrComplianceAlerts } from '@/api/dashboard';
import { useAuth } from '@/context/AuthContext';
import { userCan } from '@/hooks/usePermissions';
import { formatDate } from '@/lib/format';
import { Skeleton } from '@/components/ui/Skeleton';

export function HrComplianceAlertsCard() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const canViewDocuments = userCan(user, 'view_documents');

  const { data, isLoading, isError } = useQuery({
    queryKey: ['dashboard-hr-alerts'],
    queryFn: () => getHrComplianceAlerts(),
  });

  if (isLoading) {
    return (
      <section className="card space-y-3" aria-label={t('ux.dashboard.compliance.title')}>
        <Skeleton className="h-5 w-48" />
        <Skeleton className="h-14 w-full rounded-xl" />
      </section>
    );
  }

  if (isError || !data) {
    return null;
  }

  const totalAlerts = data.ending_probations.length + data.expiring_documents.length;
  const probationDays = data.probation_window_days ?? data.window_days;
  const expiryDays = data.expiry_window_days ?? data.window_days;

  return (
    <section className="card space-y-4" aria-labelledby="compliance-alerts-heading">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 id="compliance-alerts-heading" className="section-title">
            {t('ux.dashboard.compliance.title')}
          </h2>
          <p className="text-xs text-gray-500 dark:text-slate-400">
            {t('ux.dashboard.compliance.subtitleWindows', {
              probationDays,
              expiryDays,
              defaultValue: t('ux.dashboard.compliance.subtitle', { days: probationDays }),
            })}
          </p>
        </div>
        {totalAlerts === 0 && (
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-50 dark:bg-emerald-500/15 px-2.5 py-0.5 text-xs font-medium text-emerald-700 dark:text-emerald-300">
            <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
            {t('ux.dashboard.compliance.allClear')}
          </span>
        )}
      </div>

      {totalAlerts > 0 && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          {/* Probation reviews */}
          <div className="space-y-2">
            <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-gray-600 dark:text-slate-300">
              <UserCheck className="w-3.5 h-3.5 text-[var(--accent-1)]" aria-hidden="true" />
              {t('ux.dashboard.compliance.probationsTitle', {
                count: data.ending_probations.length,
              })}
            </div>
            {data.ending_probations.length === 0 ? (
              <p className="text-xs text-gray-500 dark:text-slate-400">
                {t('ux.dashboard.compliance.noProbations')}
              </p>
            ) : (
              <ul className="divide-y divide-gray-100 dark:divide-slate-800 rounded-xl border border-gray-100 dark:border-slate-800">
                {data.ending_probations.slice(0, 5).map((p) => (
                  <li key={p.employee_id}>
                    <Link
                      to={`/employees/${p.employee_id}`}
                      className="flex items-center justify-between gap-3 px-3 py-2 text-xs hover:bg-gray-50 dark:hover:bg-slate-800/40"
                    >
                      <div className="min-w-0">
                        <p className="font-medium text-gray-900 dark:text-slate-100 truncate">
                          {p.full_name} ({p.employee_number})
                        </p>
                        <p className="text-gray-500 dark:text-slate-400 truncate">
                          {formatDate(p.probation_end)}
                        </p>
                      </div>
                      <span
                        className={`shrink-0 rounded-full px-2 py-0.5 font-medium tabular-nums ${
                          p.days_remaining < 0
                            ? 'bg-red-50 dark:bg-red-500/15 text-red-700 dark:text-red-300'
                            : 'bg-amber-50 dark:bg-amber-500/15 text-amber-700 dark:text-amber-300'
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
            <div className="space-y-2">
              <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-gray-600 dark:text-slate-300">
                <FileWarning className="w-3.5 h-3.5 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                {t('ux.dashboard.compliance.documentsTitle', {
                  count: data.expiring_documents.length,
                })}
              </div>
              {data.expiring_documents.length === 0 ? (
                <p className="text-xs text-gray-500 dark:text-slate-400">
                  {t('ux.dashboard.compliance.noDocuments')}
                </p>
              ) : (
                <ul className="divide-y divide-gray-100 dark:divide-slate-800 rounded-xl border border-gray-100 dark:border-slate-800">
                  {data.expiring_documents.slice(0, 5).map((d) => (
                    <li key={d.id}>
                      <Link
                        to="/documents"
                        className="flex items-center justify-between gap-3 px-3 py-2 text-xs hover:bg-gray-50 dark:hover:bg-slate-800/40"
                      >
                        <div className="min-w-0">
                          <p className="font-medium text-gray-900 dark:text-slate-100 truncate">
                            {d.title}
                          </p>
                          <p className="text-gray-500 dark:text-slate-400 truncate">
                            {d.employee_name ?? d.category ?? '—'} · {formatDate(d.expiry_date)}
                          </p>
                        </div>
                        <span
                          className={`inline-flex items-center gap-1 shrink-0 rounded-full px-2 py-0.5 font-medium tabular-nums ${
                            d.days_remaining < 0
                              ? 'bg-red-50 dark:bg-red-500/15 text-red-700 dark:text-red-300'
                              : 'bg-amber-50 dark:bg-amber-500/15 text-amber-700 dark:text-amber-300'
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
