import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { AlertTriangle, Download, ScrollText, Search, X, ChevronLeft, ChevronRight } from 'lucide-react';
import { exportAuditLogs, getAuditFilterOptions, getAuditLogs, type AuditScope } from '@/api/audit';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatDateTime } from '@/lib/format';
import { hasAnyRole } from '@/lib/roles';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { AuditLog } from '@/types';

/**
 * Fallback label for a value the filter response has not supplied — a row
 * rendered before the options query resolves, or an entity type whose rows
 * exist on another page of results. Mirrors the backend's derivation closely
 * enough to read the same; the backend's version is authoritative.
 */
const formatEntityType = (entityType: string) => {
  const words = entityType.replace(/_/g, ' ').trim();
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : entityType;
};


export function AuditTrailPage() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const toast = useToast();
  const isSuperAdmin = hasAnyRole(user, ['super_admin']);
  const [scope, setScope] = useState<AuditScope>('company');
  const [search, setSearch] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [entityType, setEntityType] = useState('');
  // One record's full history. Set by clicking a row's entity id rather than by
  // typing a UUID — the point is to answer "who changed *this*, and why".
  const [entityId, setEntityId] = useState('');
  const [action, setAction] = useState('');
  const [startDate, setStartDate] = useState('');
  const [endDate, setEndDate] = useState('');
  const [page, setPage] = useState(1);
  const [selectedLog, setSelectedLog] = useState<AuditLog | null>(null);
  const [exportingFormat, setExportingFormat] = useState<'csv' | 'json' | null>(null);
  const perPage = 25;
  const activeScope = isSuperAdmin && scope !== 'company' ? scope : undefined;

  // The filter vocabulary comes from the company's own rows, so the dropdowns
  // offer exactly what exists. Cached longer than the log list: the set of
  // entity types a company writes changes when the product does, not when
  // someone clicks. A failure here leaves the dropdowns empty rather than
  // breaking the page — the log list is the point, the filters are a
  // refinement.
  const { data: filterOptions } = useQuery({
    queryKey: ['audit-logs', 'filters', activeScope ?? 'company'],
    queryFn: () => getAuditFilterOptions(activeScope),
    staleTime: 5 * 60_000,
  });
  const entityTypeOptions = useMemo(() => filterOptions?.entity_types ?? [], [filterOptions]);
  const actionOptions = useMemo(() => filterOptions?.actions ?? [], [filterOptions]);
  const actionLabels = useMemo(
    () => new Map(actionOptions.map((option) => [option.value, option.label])),
    [actionOptions],
  );
  const entityLabels = useMemo(
    () => new Map(entityTypeOptions.map((option) => [option.value, option.label])),
    [entityTypeOptions],
  );

  useEffect(() => {
    if (!search) {
      setDebouncedSearch('');
      return;
    }
    const timer = setTimeout(() => setDebouncedSearch(search), 250);
    return () => clearTimeout(timer);
  }, [search]);

  const queryFilterParams = {
    scope: activeScope,
    search: debouncedSearch.trim() || undefined,
    entity_type: entityType || undefined,
    entity_id: entityId || undefined,
    action: action || undefined,
    start_date: startDate || undefined,
    end_date: endDate || undefined,
  };

  const {
    data,
    isLoading,
    isFetching,
    isError,
    error: queryError,
    refetch,
  } = useQuery({
    queryKey: ['audit-logs', activeScope ?? 'company', debouncedSearch, entityType, entityId, action, startDate, endDate, page],
    queryFn: () => getAuditLogs({
      ...queryFilterParams,
      page,
      per_page: perPage,
    }),
    placeholderData: keepPreviousData,
  });

  const logs = data?.data ?? [];
  const total = data?.total ?? 0;
  const totalPages = Math.ceil(total / perPage);

  const clearFilters = () => {
    setSearch('');
    setEntityType('');
    setEntityId('');
    setAction('');
    setStartDate('');
    setEndDate('');
    setPage(1);
  };

  const handleExport = async (format: 'csv' | 'json') => {
    setExportingFormat(format);
    try {
      await exportAuditLogs(queryFilterParams, format);
    } catch (err) {
      toast.error(getErrorMessage(err, t('audit.exportFailed')));
    } finally {
      setExportingFormat(null);
    }
  };

  const hasFilters = Boolean(search || entityType || entityId || action || startDate || endDate);

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('audit.title')}
        subtitle={t('audit.subtitle')}
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <div className="flex items-center gap-2 text-sm text-gray-500 dark:text-slate-400 mr-2">
              <ScrollText className="w-4 h-4" aria-hidden="true" />
              <span>{t('audit.recordsCount', { count: total })}</span>
            </div>
            <button
              type="button"
              onClick={() => void handleExport('csv')}
              disabled={exportingFormat !== null}
              className="btn-secondary min-h-11 sm:min-h-9 text-xs"
            >
              <Download className="w-3.5 h-3.5" aria-hidden="true" />
              {t('audit.exportCsv')}
            </button>
            <button
              type="button"
              onClick={() => void handleExport('json')}
              disabled={exportingFormat !== null}
              className="btn-secondary min-h-11 sm:min-h-9 text-xs"
            >
              <Download className="w-3.5 h-3.5" aria-hidden="true" />
              {t('audit.exportJson')}
            </button>
          </div>
        }
      />

      {/* Filters */}
      <div className="card p-4 space-y-3">
        {isSuperAdmin && (
          <div className="flex flex-wrap items-center justify-between gap-2 pb-2 border-b border-gray-100 dark:border-slate-800">
            <span className="text-xs font-medium text-gray-600 dark:text-slate-300">
              {t('audit.scopeLabel')}
            </span>
            <div className="inline-flex rounded-xl border border-gray-200 dark:border-slate-800 bg-gray-50 dark:bg-slate-900 p-0.5">
              {(['company', 'platform', 'all'] as const).map((nextScope) => (
                <button
                  key={nextScope}
                  type="button"
                  aria-pressed={scope === nextScope}
                  onClick={() => {
                    setScope(nextScope);
                    setEntityType('');
                    setAction('');
                    setPage(1);
                  }}
                  className={`min-h-11 sm:min-h-8 px-3 rounded-lg text-xs font-medium transition-colors ${
                    scope === nextScope
                      ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                      : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                  }`}
                >
                  {t(`audit.scope.${nextScope}`)}
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-3">
          <div>
            <label htmlFor="audit-search" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
              {t('common.search')}
            </label>
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-gray-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" aria-hidden="true" />
              <input
                id="audit-search"
                type="search"
                value={search}
                onChange={(e) => { setSearch(e.target.value); setPage(1); }}
                placeholder={t('audit.searchPlaceholder')}
                className="form-input pl-8 min-h-11 sm:min-h-10"
              />
            </div>
          </div>
          <div>
            <label htmlFor="audit-entity-type" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
              {t('audit.entityType')}
            </label>
            <select
              id="audit-entity-type"
              value={entityType}
              onChange={(e) => { setEntityType(e.target.value); setPage(1); }}
              className="form-input min-h-11 sm:min-h-10"
            >
              <option value="">{t('audit.allTypes')}</option>
              {entityTypeOptions.map((option) => (
                <option key={option.value} value={option.value}>{option.label}</option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="audit-action" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
              {t('audit.action')}
            </label>
            <select
              id="audit-action"
              value={action}
              onChange={(e) => { setAction(e.target.value); setPage(1); }}
              className="form-input min-h-11 sm:min-h-10"
            >
              <option value="">{t('audit.allActions')}</option>
              {actionOptions.map((option) => (
                <option key={option.value} value={option.value}>{option.label}</option>
              ))}
            </select>
          </div>
          <div className="grid grid-cols-2 sm:contents gap-3">
            <div className="min-w-0">
              <label htmlFor="audit-start-date" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('common.from')}
              </label>
              <input
                id="audit-start-date"
                type="date"
                value={startDate}
                onChange={(e) => { setStartDate(e.target.value); setPage(1); }}
                className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-10"
              />
            </div>
            <div className="min-w-0">
              <label htmlFor="audit-end-date" className="block text-xs font-medium text-gray-600 dark:text-slate-300 mb-1">
                {t('common.to')}
              </label>
              <input
                id="audit-end-date"
                type="date"
                value={endDate}
                onChange={(e) => { setEndDate(e.target.value); setPage(1); }}
                className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-10"
              />
            </div>
          </div>
        </div>
        {(hasFilters || entityId) && (
          <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs text-gray-600 dark:text-slate-300">
              {/* The record scope has no control of its own — surface it so it can't
                  silently narrow the trail. */}
              {entityId && (
                <span className="inline-flex items-center gap-1.5 pl-2.5 pr-1 py-1 bg-gray-100 dark:bg-slate-800 rounded-full">
                  <span className="font-medium">{t('audit.record')}</span>
                  <span className="font-mono">{entityId.slice(0, 8)}...</span>
                  <button
                    type="button"
                    onClick={() => { setEntityId(''); setPage(1); }}
                    aria-label={t('audit.clearRecordFilter')}
                    className="min-h-11 min-w-11 sm:min-h-6 sm:min-w-6 inline-flex items-center justify-center rounded-full text-gray-500 dark:text-slate-400 hover:text-gray-900 dark:hover:text-slate-100 hover:bg-gray-200 dark:hover:bg-slate-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    <X className="w-3.5 h-3.5" aria-hidden="true" />
                  </button>
                </span>
              )}
            </div>
            {hasFilters && (
              <button
                type="button"
                onClick={clearFilters}
                className="min-h-11 sm:min-h-9 px-3 py-1.5 text-sm text-gray-700 dark:text-slate-200 hover:text-gray-900 dark:hover:text-white hover:bg-gray-100 dark:hover:bg-slate-800 rounded-lg inline-flex items-center gap-1.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors"
              >
                <X className="w-3.5 h-3.5" aria-hidden="true" /> {t('ux.table.clearFilters')}
              </button>
            )}
          </div>
        )}
      </div>

      {/* Table / Responsive Card Rows */}
      <div className="card p-0 overflow-hidden">
        {isLoading ? (
          <div role="status" aria-label={t('common.loading')} className="p-4 sm:p-6 space-y-3">
            {[0, 1, 2, 3, 4].map((i) => (
              <Skeleton key={i} className="h-14 w-full rounded-xl" />
            ))}
          </div>
        ) : isError ? (
          <EmptyState
            icon={AlertTriangle}
            title={t('audit.loadFailed')}
            description={getErrorMessage(queryError, t('common.error'))}
            action={
              <button type="button" onClick={() => refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        ) : logs.length === 0 ? (
          <EmptyState
            icon={ScrollText}
            title={t('audit.noLogs')}
            action={
              hasFilters ? (
                <button type="button" onClick={clearFilters} className="btn-secondary">
                  {t('ux.table.clearFilters')}
                </button>
              ) : undefined
            }
          />
        ) : (
          <div className={`overflow-x-auto transition-opacity ${isFetching ? 'opacity-60' : ''}`}>
            <table className="w-full text-sm">
              <thead className="hidden md:table-header-group">
                <tr className="border-b border-gray-100 dark:border-slate-800 bg-gray-50/50 dark:bg-slate-800/50">
                  <th className="text-left px-4 py-3 font-medium text-gray-600 dark:text-slate-300">{t('audit.timestamp')}</th>
                  <th className="text-left px-4 py-3 font-medium text-gray-600 dark:text-slate-300">{t('audit.user')}</th>
                  <th className="text-left px-4 py-3 font-medium text-gray-600 dark:text-slate-300">{t('audit.entity')}</th>
                  <th className="text-left px-4 py-3 font-medium text-gray-600 dark:text-slate-300">{t('audit.action')}</th>
                  <th className="text-left px-4 py-3 font-medium text-gray-600 dark:text-slate-300">{t('audit.details')}</th>
                </tr>
              </thead>
              <tbody>
                {logs.map((log) => (
                  <tr
                    key={log.id}
                    tabIndex={0}
                    onClick={() => setSelectedLog(log)}
                    onKeyDown={(e) => {
                      if (e.target !== e.currentTarget) return;
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        setSelectedLog(log);
                      }
                    }}
                    className="block md:table-row p-4 md:p-0 space-y-1.5 md:space-y-0 border-b border-gray-100 dark:border-slate-800/70 hover:bg-gray-50/80 dark:hover:bg-slate-800/40 cursor-pointer transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ring)]"
                  >
                    <td className="block md:table-cell md:px-4 md:py-3 text-xs md:text-sm text-gray-600 dark:text-slate-300 md:whitespace-nowrap">
                      {formatDateTime(log.created_at)}
                    </td>
                    <td className="block md:table-cell md:px-4 md:py-3">
                      <div className="font-medium md:font-normal text-gray-900 dark:text-slate-100">{log.user_full_name || '—'}</div>
                      <div className="text-xs text-gray-600 dark:text-slate-400 break-all">{log.user_email}</div>
                    </td>
                    <td className="inline-block mr-2 md:mr-0 md:table-cell md:px-4 md:py-3">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="inline-flex px-2 py-0.5 text-xs font-medium bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300 rounded-full">
                          {entityLabels.get(log.entity_type) ?? formatEntityType(log.entity_type)}
                        </span>
                        {log.company_id === null && (
                          <span className="inline-flex px-2 py-0.5 text-[11px] font-medium bg-indigo-50 dark:bg-indigo-500/15 text-indigo-700 dark:text-indigo-300 rounded-full">
                            {t('audit.platformBadge')}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="inline-block md:table-cell md:px-4 md:py-3">
                      <ActionBadge action={log.action} label={actionLabels.get(log.action)} />
                    </td>
                    <td className="block md:table-cell md:px-4 md:py-3 text-gray-600 dark:text-slate-300 text-xs md:max-w-[280px]">
                      <div className="md:truncate">{log.description || '—'}</div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {/* Pagination */}
        {totalPages > 1 && (
          <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 border-t border-gray-100 dark:border-slate-800">
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('common.pageOfTotal', { page, totalPages, total })}
            </p>
            <div className="flex gap-1">
              <button
                type="button"
                onClick={() => setPage(p => Math.max(1, p - 1))}
                disabled={page <= 1}
                aria-label={t('common.previousPage')}
                className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center rounded-lg text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800 disabled:opacity-30 disabled:cursor-not-allowed"
              >
                <ChevronLeft className="w-4 h-4" aria-hidden="true" />
              </button>
              <button
                type="button"
                onClick={() => setPage(p => Math.min(totalPages, p + 1))}
                disabled={page >= totalPages}
                aria-label={t('common.nextPage')}
                className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center rounded-lg text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800 disabled:opacity-30 disabled:cursor-not-allowed"
              >
                <ChevronRight className="w-4 h-4" aria-hidden="true" />
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Detail Modal */}
      {selectedLog && (
        <AuditDetailModal
          log={selectedLog}
          entityLabel={entityLabels.get(selectedLog.entity_type)}
          actionLabel={actionLabels.get(selectedLog.action)}
          onFilterEntity={(id) => {
            setEntityId(id);
            setPage(1);
            setSelectedLog(null);
          }}
          onClose={() => setSelectedLog(null)}
        />
      )}
    </div>
  );
}

/**
 * Colour is keyed on the action's leading verb, not the whole string.
 *
 * The backend writes three conventions for the same verbs — `create`,
 * `create_employee`, `create_claim_admin` — so an exact-match palette coloured
 * 9 of the 31 real actions and left the rest grey. Matching the verb covers all
 * three shapes with one entry each.
 *
 * Deliberately a partial map over `string` with a total default rather than an
 * exhaustive `Record` over a union of known actions: the action vocabulary
 * lives in the database, TypeScript cannot check a runtime list, and a union
 * hand-written here would be one more copy with nothing to catch it drifting.
 * An unrecognised verb renders grey, which is visibly plain rather than broken.
 */
const ACTION_VERB_COLORS: Record<string, string> = {
  create: 'bg-green-50 text-green-700 dark:bg-emerald-500/15 dark:text-emerald-300',
  update: 'bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300',
  delete: 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300',
  revoke: 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300',
  approve: 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300',
  submit: 'bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300',
  return: 'bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300',
  lock: 'bg-gray-900 text-white dark:bg-slate-200 dark:text-slate-900',
  reject: 'bg-orange-50 text-orange-700 dark:bg-orange-500/15 dark:text-orange-300',
  cancel: 'bg-yellow-50 text-yellow-700 dark:bg-yellow-500/15 dark:text-yellow-300',
  process: 'bg-[var(--accent-soft)] text-[var(--accent-1)]',
  send: 'bg-sky-50 text-sky-700 dark:bg-sky-500/15 dark:text-sky-300',
  bulk: 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300',
};

function actionBadgeClass(action: string): string {
  const verb = action.split('_')[0];
  return ACTION_VERB_COLORS[verb] ?? 'bg-gray-50 text-gray-700 dark:bg-slate-800 dark:text-slate-300';
}

function ActionBadge({ action, label }: { action: string; label?: string }) {
  return (
    <span
      className={`inline-flex px-2 py-0.5 text-xs font-medium rounded-full ${actionBadgeClass(action)}`}
    >
      {label ?? action}
    </span>
  );
}

function formatAuditValue(val: unknown): string {
  if (val === undefined) return '—';
  if (val === null) return 'null';
  if (typeof val === 'string') return val === '' ? '""' : val;
  if (typeof val === 'number' || typeof val === 'boolean') return String(val);
  return JSON.stringify(val);
}

function AuditDetailModal({
  log,
  entityLabel,
  actionLabel,
  onFilterEntity,
  onClose,
}: {
  log: AuditLog;
  entityLabel?: string;
  actionLabel?: string;
  onFilterEntity: (entityId: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const isDesktop = useMediaQuery('(min-width: 640px)', true);
  const hasOld = Boolean(log.old_values && Object.keys(log.old_values).length > 0);
  const hasNew = Boolean(log.new_values && Object.keys(log.new_values).length > 0);
  const diffRows = useMemo(() => {
    if (!hasOld && !hasNew) return [];
    const oldObj = log.old_values ?? {};
    const newObj = log.new_values ?? {};
    const keys = Array.from(new Set([...Object.keys(oldObj), ...Object.keys(newObj)])).sort();
    return keys.map((key) => {
      const oldPresent = Object.prototype.hasOwnProperty.call(oldObj, key);
      const newPresent = Object.prototype.hasOwnProperty.call(newObj, key);
      const oldVal = oldPresent ? oldObj[key] : undefined;
      const newVal = newPresent ? newObj[key] : undefined;
      const changed =
        oldPresent !== newPresent || JSON.stringify(oldVal) !== JSON.stringify(newVal);
      return { key, oldVal, newVal, changed };
    });
  }, [hasOld, hasNew, log.old_values, log.new_values]);

  return (
    <Modal
      open
      onClose={onClose}
      title={t('audit.detailTitle')}
      maxWidth="max-w-2xl"
      footer={
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:items-center sm:justify-between">
          <div>
            {log.entity_id && (
              <button
                type="button"
                onClick={() => onFilterEntity(log.entity_id!)}
                className="btn-secondary w-full sm:w-auto min-h-11 sm:min-h-10"
              >
                {t('audit.showRecordHistory')}
              </button>
            )}
          </div>
          <button type="button" onClick={onClose} className="btn-primary w-full sm:w-auto min-h-11 sm:min-h-10">
            {t('common.close')}
          </button>
        </div>
      }
    >
      <div className="space-y-4">
        <p className="text-xs text-gray-600 dark:text-slate-400 -mt-2">{formatDateTime(log.created_at)}</p>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 text-sm">
          <div>
            <p className="text-gray-600 dark:text-slate-400">{t('audit.user')}</p>
            <p className="font-medium text-gray-900 dark:text-slate-100">{log.user_full_name || '—'}</p>
            <p className="text-xs text-gray-600 dark:text-slate-400 break-all">{log.user_email}</p>
          </div>
          <div>
            <p className="text-gray-500 dark:text-slate-400">{t('audit.ipAddress')}</p>
            <p className="font-medium text-gray-900 dark:text-slate-100">{log.ip_address || '-'}</p>
          </div>
          <div>
            <p className="text-gray-500 dark:text-slate-400">{t('audit.entityType')}</p>
            <div className="flex flex-wrap items-center gap-1.5">
              <p className="font-medium text-gray-900 dark:text-slate-100">{entityLabel ?? formatEntityType(log.entity_type)}</p>
              {log.company_id === null && (
                <span className="inline-flex px-2 py-0.5 text-[11px] font-medium bg-indigo-50 dark:bg-indigo-500/15 text-indigo-700 dark:text-indigo-300 rounded-full">
                  {t('audit.platformBadge')}
                </span>
              )}
            </div>
          </div>
          <div>
            <p className="text-gray-500 dark:text-slate-400">{t('audit.action')}</p>
            <ActionBadge action={log.action} label={actionLabel} />
          </div>
          <div className="sm:col-span-2">
            <p className="text-gray-500 dark:text-slate-400">{t('audit.entityId')}</p>
            <p className="font-mono text-xs text-gray-800 dark:text-slate-200 break-all">{log.entity_id || '-'}</p>
          </div>
          <div className="sm:col-span-2">
            <p className="text-gray-500 dark:text-slate-400">{t('common.description')}</p>
            <p className="font-medium text-gray-900 dark:text-slate-100 break-words">{log.description || '-'}</p>
          </div>
          <div className="sm:col-span-2">
            <p className="text-gray-500 dark:text-slate-400">{t('audit.userAgent')}</p>
            <p className="text-xs text-gray-600 dark:text-slate-300 break-all">{log.user_agent || '-'}</p>
          </div>
        </div>

        {diffRows.length > 0 && (
          <div className="space-y-3">
            <h3 className="text-sm font-medium text-gray-700 dark:text-slate-300">{t('audit.changesTitle')}</h3>
            {!isDesktop ? (
              <div className="border border-gray-200 dark:border-slate-700 rounded-xl divide-y divide-gray-100 dark:divide-slate-800 overflow-hidden">
                {diffRows.map((row) => (
                  <div
                    key={row.key}
                    data-changed={row.changed ? 'true' : 'false'}
                    className={`p-3 space-y-1.5 text-xs ${row.changed ? 'bg-amber-50/40 dark:bg-amber-500/5' : ''}`}
                  >
                    <p className="font-mono font-semibold text-gray-900 dark:text-slate-100 break-words">
                      {row.key}
                    </p>
                    <div className="space-y-1">
                      <div
                        className={`rounded-md px-2 py-1 font-mono break-all ${
                          row.changed && row.oldVal !== undefined
                            ? 'text-red-700 dark:text-red-300 bg-red-50/70 dark:bg-red-500/10'
                            : 'text-gray-500 dark:text-slate-400 bg-gray-50 dark:bg-slate-800/40'
                        }`}
                      >
                        <span className="font-sans text-[10px] uppercase tracking-wider text-gray-500 dark:text-slate-400 block">
                          {t('audit.previousValues')}
                        </span>
                        {formatAuditValue(row.oldVal)}
                      </div>
                      <div
                        className={`rounded-md px-2 py-1 font-mono break-all ${
                          row.changed && row.newVal !== undefined
                            ? 'text-green-700 dark:text-emerald-300 bg-green-50/70 dark:bg-emerald-500/10'
                            : 'text-gray-500 dark:text-slate-400 bg-gray-50 dark:bg-slate-800/40'
                        }`}
                      >
                        <span className="font-sans text-[10px] uppercase tracking-wider text-gray-500 dark:text-slate-400 block">
                          {t('audit.newValues')}
                        </span>
                        {formatAuditValue(row.newVal)}
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <div className="border border-gray-200 dark:border-slate-700 rounded-xl overflow-x-auto">
                <table className="w-full text-xs">
                  <thead>
                    <tr className="bg-gray-50 dark:bg-slate-800/70 border-b border-gray-200 dark:border-slate-700">
                      <th className="text-left px-3 py-2 font-medium text-gray-600 dark:text-slate-300">{t('audit.field')}</th>
                      <th className="text-left px-3 py-2 font-medium text-gray-600 dark:text-slate-300">{t('audit.previousValues')}</th>
                      <th className="text-left px-3 py-2 font-medium text-gray-600 dark:text-slate-300">{t('audit.newValues')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {diffRows.map((row) => (
                      <tr
                        key={row.key}
                        data-changed={row.changed ? 'true' : 'false'}
                        className={`border-b border-gray-100 dark:border-slate-800 last:border-0 ${
                          row.changed ? 'bg-amber-50/40 dark:bg-amber-500/5' : ''
                        }`}
                      >
                        <td className="px-3 py-2 font-mono font-medium text-gray-800 dark:text-slate-200 align-top whitespace-nowrap">
                          {row.key}
                        </td>
                        <td
                          className={`px-3 py-2 font-mono break-all align-top ${
                            row.changed && row.oldVal !== undefined
                              ? 'text-red-700 dark:text-red-300 bg-red-50/60 dark:bg-red-500/10'
                              : 'text-gray-500 dark:text-slate-400'
                          }`}
                        >
                          {formatAuditValue(row.oldVal)}
                        </td>
                        <td
                          className={`px-3 py-2 font-mono break-all align-top ${
                            row.changed && row.newVal !== undefined
                              ? 'text-green-700 dark:text-emerald-300 bg-green-50/60 dark:bg-emerald-500/10'
                              : 'text-gray-500 dark:text-slate-400'
                          }`}
                        >
                          {formatAuditValue(row.newVal)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}

            <details className="text-xs">
              <summary className="min-h-11 sm:min-h-0 flex items-center cursor-pointer text-gray-500 dark:text-slate-400 hover:text-gray-800 dark:hover:text-slate-200 select-none font-medium">
                {t('audit.rawJson')}
              </summary>
              <div className="mt-2 space-y-2">
                {hasOld && (
                  <pre className="bg-red-50 dark:bg-red-500/10 text-red-900 dark:text-red-200 rounded-lg p-3 overflow-x-auto max-h-40">
                    {JSON.stringify(log.old_values, null, 2)}
                  </pre>
                )}
                {hasNew && (
                  <pre className="bg-green-50 dark:bg-emerald-500/10 text-green-900 dark:text-emerald-200 rounded-lg p-3 overflow-x-auto max-h-40">
                    {JSON.stringify(log.new_values, null, 2)}
                  </pre>
                )}
              </div>
            </details>
          </div>
        )}
      </div>
    </Modal>
  );
}
