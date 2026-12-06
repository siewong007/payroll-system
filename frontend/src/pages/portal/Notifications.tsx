import { useMemo, useState } from 'react';
import { useNavigate } from 'react-router';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, Bell, Check, CheckCheck, ChevronRight, Loader2, SlidersHorizontal, Trash2 } from 'lucide-react';
import {
  deleteNotification,
  getNotificationCount,
  getNotificationPreferences,
  getNotifications,
  markAllRead,
  markAsRead,
  updateNotificationPreferences,
  type Notification,
  type NotificationCategory,
  type NotificationPreferenceItem,
} from '@/api/notifications';
import { NotificationActivationCard } from '@/components/pwa/NotificationActivationCard';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { formatDateTime } from '@/lib/format';
import { formatNotification, notificationTarget } from '@/lib/notifications';
import { useToast } from '@/lib/toast';
import { userCan } from '@/hooks/usePermissions';
import { getErrorMessage } from '@/lib/utils';

const PAGE_SIZE = 50;

const NOTIFICATION_CATEGORIES: NotificationCategory[] = [
  'payroll',
  'approvals',
  'shifts',
  'attendance',
  'compliance',
  'system',
];

export function Notifications() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [view, setView] = useState<'inbox' | 'preferences'>('inbox');
  const [filter, setFilter] = useState<'all' | 'unread'>('all');
  const [category, setCategory] = useState<NotificationCategory | ''>('');
  const [offset, setOffset] = useState(0);
  const [priorItems, setPriorItems] = useState<Notification[]>([]);
  const [markingId, setMarkingId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [draftPrefs, setDraftPrefs] = useState<NotificationPreferenceItem[] | null>(null);
  const hasCompany = Boolean(user?.company_id);
  const hasEmployee = Boolean(user?.employee_id);
  const canOpenApprovals = hasCompany && userCan(user, 'view_approvals');
  const canViewPayroll = hasCompany && userCan(user, 'view_payroll');

  const {
    data: pageItems = [],
    isLoading,
    isFetching,
    isError,
    error,
    refetch,
  } = useQuery({
    queryKey: ['notifications', filter, category, offset],
    queryFn: () =>
      getNotifications({
        unread_only: filter === 'unread',
        limit: PAGE_SIZE,
        offset,
        category: category || undefined,
      }),
    enabled: hasCompany,
  });

  const notifications = useMemo(() => {
    if (priorItems.length === 0) return pageItems;
    const map = new Map<string, Notification>();
    for (const item of priorItems) map.set(item.id, item);
    for (const item of pageItems) map.set(item.id, item);
    return Array.from(map.values());
  }, [priorItems, pageItems]);

  const hasMore = pageItems.length === PAGE_SIZE;

  const { data: countData } = useQuery({
    queryKey: ['notification-count'],
    queryFn: getNotificationCount,
    enabled: hasCompany,
  });

  const {
    data: prefsData,
    isLoading: prefsLoading,
    isError: prefsError,
    error: prefsErrorObj,
    refetch: refetchPrefs,
  } = useQuery({
    queryKey: ['notification-preferences'],
    queryFn: getNotificationPreferences,
    enabled: hasCompany && view === 'preferences',
  });

  const effectivePrefs = useMemo(
    () => draftPrefs ?? prefsData ?? [],
    [draftPrefs, prefsData],
  );

  const savePrefsM = useMutation({
    mutationFn: updateNotificationPreferences,
    onSuccess: (saved) => {
      setDraftPrefs(saved);
      queryClient.setQueryData(['notification-preferences'], saved);
      toast.success(t('portal.notifications.preferencesSaved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const markReadM = useMutation({
    mutationFn: markAsRead,
    onMutate: (id) => setMarkingId(id),
    onSuccess: (_data, id) => {
      setPriorItems((prev) => prev.map((n) => (n.id === id ? { ...n, is_read: true } : n)));
      queryClient.invalidateQueries({ queryKey: ['notifications'] });
      queryClient.invalidateQueries({ queryKey: ['notification-count'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
    onSettled: () => setMarkingId(null),
  });

  const markAllM = useMutation({
    mutationFn: markAllRead,
    onSuccess: () => {
      setPriorItems((prev) => prev.map((n) => ({ ...n, is_read: true })));
      queryClient.invalidateQueries({ queryKey: ['notifications'] });
      queryClient.invalidateQueries({ queryKey: ['notification-count'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const deleteM = useMutation({
    mutationFn: deleteNotification,
    onMutate: (id) => setDeletingId(id),
    onSuccess: (_data, id) => {
      setPriorItems((prev) => prev.filter((n) => n.id !== id));
      queryClient.invalidateQueries({ queryKey: ['notifications'] });
      queryClient.invalidateQueries({ queryKey: ['notification-count'] });
      toast.success(t('portal.notifications.deleted'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
    onSettled: () => setDeletingId(null),
  });

  const handleFilterChange = (next: 'all' | 'unread') => {
    setFilter(next);
    setOffset(0);
    setPriorItems([]);
  };

  const handleCategoryChange = (next: NotificationCategory | '') => {
    setCategory(next);
    setOffset(0);
    setPriorItems([]);
  };

  const togglePrefChannel = (
    cat: NotificationCategory,
    field: 'in_app_enabled' | 'push_enabled' | 'email_enabled',
    checked: boolean,
  ) => {
    const base = effectivePrefs.length > 0 ? effectivePrefs : NOTIFICATION_CATEGORIES.map((c) => ({
      category: c,
      in_app_enabled: true,
      push_enabled: true,
      email_enabled: true,
    }));
    const next = base.map((item) =>
      item.category === cat ? { ...item, [field]: checked } : item,
    );
    setDraftPrefs(next);
  };

  const typeStyles: Record<string, string> = {
    leave_approved: 'text-emerald-600 dark:text-emerald-300 bg-emerald-50 dark:bg-emerald-500/15',
    leave_rejected: 'text-red-600 dark:text-red-300 bg-red-50 dark:bg-red-500/15',
    leave_submitted: 'text-gray-900 dark:text-slate-200 bg-gray-100 dark:bg-slate-800',
    claim_approved: 'text-emerald-600 dark:text-emerald-300 bg-emerald-50 dark:bg-emerald-500/15',
    claim_rejected: 'text-red-600 dark:text-red-300 bg-red-50 dark:bg-red-500/15',
    claim_submitted: 'text-gray-900 dark:text-slate-200 bg-gray-100 dark:bg-slate-800',
    overtime_approved: 'text-emerald-600 dark:text-emerald-300 bg-emerald-50 dark:bg-emerald-500/15',
    overtime_rejected: 'text-red-600 dark:text-red-300 bg-red-50 dark:bg-red-500/15',
    overtime_submitted: 'text-gray-900 dark:text-slate-200 bg-gray-100 dark:bg-slate-800',
    payroll_processed: 'text-[var(--accent-1)] bg-[var(--accent-soft)]',
    payroll_submitted: 'text-blue-700 dark:text-blue-300 bg-blue-50 dark:bg-blue-500/15',
    payroll_approved: 'text-emerald-600 dark:text-emerald-300 bg-emerald-50 dark:bg-emerald-500/15',
    payroll_returned: 'text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-500/15',
    payroll_reversed: 'text-red-600 dark:text-red-300 bg-red-50 dark:bg-red-500/15',
    shift_published: 'text-[var(--accent-1)] bg-[var(--accent-soft)]',
    attendance_absent: 'text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-500/15',
    device_approved: 'text-emerald-600 dark:text-emerald-300 bg-emerald-50 dark:bg-emerald-500/15',
    device_revoked: 'text-red-600 dark:text-red-300 bg-red-50 dark:bg-red-500/15',
    compliance_probation_expiring: 'text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-500/15',
    compliance_document_expiring: 'text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-500/15',
    general: 'text-gray-600 dark:text-slate-300 bg-gray-100 dark:bg-slate-800',
  };

  const unreadCount = countData?.unread ?? notifications.filter((n: Notification) => !n.is_read).length;
  const visibleNotifications =
    filter === 'unread' ? notifications.filter((n: Notification) => !n.is_read) : notifications;

  const handleOpenNotification = (n: Notification) => {
    if (!n.is_read) {
      markReadM.mutate(n.id);
    }
    const target = notificationTarget(n, canOpenApprovals, hasEmployee, canViewPayroll);
    if (target) {
      navigate(target);
    }
  };

  return (
    <div className="space-y-6">
      <PageHeader
        className="mb-0"
        title={t('portal.notifications.title')}
        subtitle={
          unreadCount > 0
            ? t('portal.notifications.unread', { count: unreadCount })
            : undefined
        }
        actions={
          <div className="flex flex-wrap items-center justify-between gap-2 w-full sm:w-auto">
            <div className="inline-flex rounded-xl border border-gray-200 dark:border-slate-800 bg-white dark:bg-slate-900 p-0.5">
              <button
                type="button"
                onClick={() => setView('inbox')}
                aria-pressed={view === 'inbox'}
                className={`min-h-11 sm:min-h-9 px-3 rounded-lg text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  view === 'inbox'
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                    : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                }`}
              >
                {t('portal.notifications.inboxTab')}
              </button>
              <button
                type="button"
                onClick={() => { setDraftPrefs(null); setView('preferences'); }}
                aria-pressed={view === 'preferences'}
                className={`min-h-11 sm:min-h-9 px-3 rounded-lg text-xs font-medium inline-flex items-center gap-1.5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  view === 'preferences'
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                    : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                }`}
              >
                <SlidersHorizontal className="w-3.5 h-3.5" aria-hidden="true" />
                {t('portal.notifications.preferencesTab')}
              </button>
            </div>
            {view === 'inbox' && (
              <>
                <div className="inline-flex rounded-xl border border-gray-200 dark:border-slate-800 bg-white dark:bg-slate-900 p-0.5">
                  <button
                    type="button"
                    onClick={() => handleFilterChange('all')}
                    aria-pressed={filter === 'all'}
                    className={`min-h-11 sm:min-h-9 px-3 rounded-lg text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                      filter === 'all'
                        ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                        : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                    }`}
                  >
                    {t('portal.notifications.allTab')}
                  </button>
                  <button
                    type="button"
                    onClick={() => handleFilterChange('unread')}
                    aria-pressed={filter === 'unread'}
                    className={`min-h-11 sm:min-h-9 px-3 rounded-lg text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                      filter === 'unread'
                        ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                        : 'text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white'
                    }`}
                  >
                    {t('portal.notifications.unreadTab')}
                  </button>
                </div>
                {unreadCount > 0 && (
                  <button type="button" onClick={() => markAllM.mutate()} disabled={markAllM.isPending} className="btn-secondary">
                    <CheckCheck className="w-4 h-4" aria-hidden="true" /> {t('portal.notifications.markAllRead')}
                  </button>
                )}
              </>
            )}
          </div>
        }
      />

      <NotificationActivationCard compact />

      {view === 'preferences' ? (
        <div className="card p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="text-base font-semibold text-gray-900 dark:text-slate-100">
                {t('portal.notifications.preferencesTitle')}
              </h2>
              <p className="text-xs text-gray-600 dark:text-slate-400 mt-0.5">
                {t('portal.notifications.preferencesSubtitle')}
              </p>
            </div>
            <button
              type="button"
              onClick={() => savePrefsM.mutate(effectivePrefs)}
              disabled={savePrefsM.isPending || prefsLoading || effectivePrefs.length === 0}
              className="btn-primary"
            >
              {savePrefsM.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('common.save')}
            </button>
          </div>

          {prefsLoading ? (
            <div className="space-y-3">
              {[0, 1, 2].map((i) => (
                <Skeleton key={i} className="h-12 w-full rounded-xl" />
              ))}
            </div>
          ) : prefsError ? (
            <EmptyState
              icon={AlertTriangle}
              title={t('portal.notifications.loadFailed')}
              description={getErrorMessage(prefsErrorObj, t('common.error'))}
              action={
                <button type="button" onClick={() => void refetchPrefs()} className="btn-secondary">
                  {t('common.retry')}
                </button>
              }
            />
          ) : (
            <div className="overflow-x-auto border border-gray-200 dark:border-slate-800 rounded-xl">
              <table className="w-full text-sm">
                <thead>
                  <tr className="bg-gray-50 dark:bg-slate-800/60 border-b border-gray-200 dark:border-slate-800">
                    <th className="text-left px-4 py-2.5 font-medium text-gray-700 dark:text-slate-300">
                      {t('portal.notifications.categoryColumn')}
                    </th>
                    <th className="text-center px-4 py-2.5 font-medium text-gray-700 dark:text-slate-300">
                      {t('portal.notifications.channelInApp')}
                    </th>
                    <th className="text-center px-4 py-2.5 font-medium text-gray-700 dark:text-slate-300">
                      {t('portal.notifications.channelPush')}
                    </th>
                    <th className="text-center px-4 py-2.5 font-medium text-gray-700 dark:text-slate-300">
                      {t('portal.notifications.channelEmail')}
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
                  {effectivePrefs.map((pref) => (
                    <tr key={pref.category}>
                      <td className="px-4 py-3 font-medium text-gray-900 dark:text-slate-100">
                        {t(`portal.notifications.categories.${pref.category}`)}
                      </td>
                      <td className="px-4 py-3 text-center">
                        <input
                          type="checkbox"
                          aria-label={`${t(`portal.notifications.categories.${pref.category}`)} — ${t('portal.notifications.channelInApp')}`}
                          checked={pref.in_app_enabled}
                          onChange={(e) => togglePrefChannel(pref.category, 'in_app_enabled', e.target.checked)}
                          className="h-4 w-4 rounded border-gray-300 text-[var(--accent-1)] focus:ring-[var(--ring)]"
                        />
                      </td>
                      <td className="px-4 py-3 text-center">
                        <input
                          type="checkbox"
                          aria-label={`${t(`portal.notifications.categories.${pref.category}`)} — ${t('portal.notifications.channelPush')}`}
                          checked={pref.push_enabled}
                          onChange={(e) => togglePrefChannel(pref.category, 'push_enabled', e.target.checked)}
                          className="h-4 w-4 rounded border-gray-300 text-[var(--accent-1)] focus:ring-[var(--ring)]"
                        />
                      </td>
                      <td className="px-4 py-3 text-center">
                        <input
                          type="checkbox"
                          aria-label={`${t(`portal.notifications.categories.${pref.category}`)} — ${t('portal.notifications.channelEmail')}`}
                          checked={pref.email_enabled}
                          onChange={(e) => togglePrefChannel(pref.category, 'email_enabled', e.target.checked)}
                          className="h-4 w-4 rounded border-gray-300 text-[var(--accent-1)] focus:ring-[var(--ring)]"
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      ) : (
        <>
          <div className="flex flex-wrap gap-1.5" role="group" aria-label={t('portal.notifications.categoryColumn')}>
            <button
              type="button"
              onClick={() => handleCategoryChange('')}
              aria-pressed={category === ''}
              className={`min-h-11 sm:min-h-8 px-3 rounded-full text-xs font-medium border transition-colors ${
                category === ''
                  ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] border-transparent'
                  : 'bg-white dark:bg-slate-900 text-gray-600 dark:text-slate-300 border-gray-200 dark:border-slate-700 hover:bg-gray-50 dark:hover:bg-slate-800'
              }`}
            >
              {t('portal.notifications.allCategories')}
            </button>
            {NOTIFICATION_CATEGORIES.map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => handleCategoryChange(cat)}
                aria-pressed={category === cat}
                className={`min-h-11 sm:min-h-8 px-3 rounded-full text-xs font-medium border transition-colors ${
                  category === cat
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] border-transparent'
                    : 'bg-white dark:bg-slate-900 text-gray-600 dark:text-slate-300 border-gray-200 dark:border-slate-700 hover:bg-gray-50 dark:hover:bg-slate-800'
                }`}
              >
                {t(`portal.notifications.categories.${cat}`)}
              </button>
            ))}
          </div>

      {isLoading ? (
        <div
          role="status"
          aria-busy="true"
          aria-label={t('common.loading')}
          className="card !p-0 divide-y divide-gray-100 dark:divide-slate-800 overflow-hidden"
        >
          {[0, 1, 2, 3].map((i) => (
            <div key={i} className="flex items-start gap-3 px-4 sm:px-5 py-4">
              <Skeleton className="w-9 h-9 rounded-xl shrink-0" />
              <div className="flex-1 space-y-2">
                <Skeleton className="h-4 w-44" />
                <Skeleton className="h-3.5 w-3/4" />
                <Skeleton className="h-3 w-28" />
              </div>
            </div>
          ))}
        </div>
      ) : isError ? (
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('portal.notifications.loadFailed')}
            description={getErrorMessage(error, t('portal.notifications.loadFailed'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : visibleNotifications.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={Bell}
            title={filter === 'unread' ? t('portal.notifications.emptyUnread') : t('portal.notifications.empty')}
            action={
              filter === 'unread' ? (
                <button type="button" onClick={() => handleFilterChange('all')} className="btn-secondary">
                  {t('portal.notifications.allTab')}
                </button>
              ) : undefined
            }
          />
        </div>
      ) : (
        <div className={`card !p-0 divide-y divide-gray-100 dark:divide-slate-800 overflow-hidden ${isFetching && !isLoading ? 'opacity-75 transition-opacity' : ''}`}>
          {visibleNotifications.map((n: Notification) => {
            const target = notificationTarget(n, canOpenApprovals, hasEmployee, canViewPayroll);
            const formatted = formatNotification(n, t);
            const isInteractive = !n.is_read || Boolean(target);
            const content = (
              <>
                <div className={`w-9 h-9 rounded-xl flex items-center justify-center shrink-0 mt-0.5 ${
                  typeStyles[n.notification_type] ??
                  (n.notification_type.startsWith('compliance_')
                    ? 'text-amber-700 dark:text-amber-300 bg-amber-50 dark:bg-amber-500/15'
                    : typeStyles.general)
                }`}>
                  <Bell className="w-4 h-4" aria-hidden="true" />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-start gap-2">
                    <p className={`text-sm line-clamp-2 ${n.is_read ? 'text-gray-700 dark:text-slate-200' : 'text-gray-900 dark:text-white font-semibold'}`}>
                      {formatted.title}
                    </p>
                    {target && (
                      <ChevronRight className="w-3.5 h-3.5 text-gray-400 dark:text-slate-500 shrink-0 mt-1" aria-hidden="true" />
                    )}
                  </div>
                  <p className="text-sm text-gray-600 dark:text-slate-300 mt-0.5 break-words">{formatted.message}</p>
                  <p className="text-xs text-gray-500 dark:text-slate-400 mt-1.5 tabular-nums">
                    {formatDateTime(n.created_at)}
                  </p>
                </div>
              </>
            );
            return (
              <div
                key={n.id}
                className={`flex items-start gap-3 px-4 sm:px-5 py-4 transition-all-fast ${
                  n.is_read
                    ? 'bg-white dark:bg-slate-900'
                    : 'bg-[var(--accent-soft)]'
                }`}
              >
                {isInteractive ? (
                  <button
                    type="button"
                    onClick={() => handleOpenNotification(n)}
                    className="flex-1 flex items-start gap-3.5 text-left min-w-0 rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    {content}
                  </button>
                ) : (
                  <div className="flex-1 flex items-start gap-3.5 text-left min-w-0">
                    {content}
                  </div>
                )}
                {!n.is_read && Boolean(target) && (
                  <button
                    type="button"
                    disabled={markingId === n.id && markReadM.isPending}
                    onClick={() => markReadM.mutate(n.id)}
                    aria-label={`${t('portal.notifications.markRead')} — ${formatted.title}`}
                    className="shrink-0 min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-white hover:bg-gray-100 dark:hover:bg-slate-800 rounded-lg disabled:opacity-50 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    title={t('portal.notifications.markRead')}
                  >
                    <Check className="w-4 h-4" aria-hidden="true" />
                  </button>
                )}
                <button
                  type="button"
                  disabled={deletingId === n.id && deleteM.isPending}
                  onClick={() => deleteM.mutate(n.id)}
                  aria-label={`${t('portal.notifications.delete')} — ${formatted.title}`}
                  className="shrink-0 min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-gray-400 dark:text-slate-500 hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 rounded-lg disabled:opacity-50 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  title={t('portal.notifications.delete')}
                >
                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                </button>
              </div>
            );
          })}
        </div>
      )}
      {hasMore && (
        <div className="flex justify-center">
          <button
            type="button"
            disabled={isFetching}
            onClick={() => {
              setPriorItems(notifications);
              setOffset((prev) => prev + PAGE_SIZE);
            }}
            className="btn-secondary"
          >
            {isFetching && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
            {t('portal.notifications.loadMore')}
          </button>
        </div>
      )}
        </>
      )}
    </div>
  );
}
