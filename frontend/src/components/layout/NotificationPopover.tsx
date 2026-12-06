import { useEffect, useRef, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Bell, CheckCheck } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import * as notificationsApi from '@/api/notifications';
import type { Notification } from '@/api/notifications';
import { useAuth } from '@/context/AuthContext';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { userCan } from '@/hooks/usePermissions';
import { formatDateTime } from '@/lib/format';
import { formatNotification, notificationTarget } from '@/lib/notifications';
import { Skeleton } from '@/components/ui/Skeleton';

interface NotificationPopoverProps {
  notificationsHref: string;
  unreadCount: number;
  isOnNotificationsRoute: boolean;
  bellClassName?: string;
  badgeClassName?: string;
}

function safeApiMethod<K extends 'getNotifications' | 'markAsRead' | 'markAllRead'>(
  key: K,
): (typeof notificationsApi)[K] | null {
  try {
    const fn = notificationsApi[key];
    return typeof fn === 'function' ? fn : null;
  } catch {
    return null;
  }
}

export function NotificationPopover({
  notificationsHref,
  unreadCount,
  isOnNotificationsRoute,
  bellClassName = 'w-4 h-4',
  badgeClassName = 'absolute top-1.5 right-1.5 md:top-0.5 md:right-0.5',
}: NotificationPopoverProps) {
  const { t } = useTranslation();
  const { user } = useAuth();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const isDesktop = useMediaQuery('(min-width: 768px)', false);
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  const getNotificationsFn = safeApiMethod('getNotifications');
  const markAsReadFn = safeApiMethod('markAsRead');
  const markAllReadFn = safeApiMethod('markAllRead');
  const canFetchNotifications = Boolean(getNotificationsFn);
  const canMarkRead = Boolean(markAsReadFn);
  const canMarkAllRead = Boolean(markAllReadFn);
  const canOpenApprovals = Boolean(user?.company_id) && userCan(user, 'view_approvals');
  const hasEmployee = Boolean(user?.employee_id);

  useEffect(() => {
    if (!open) return;
    const onMouseDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
      }
    };
    document.addEventListener('mousedown', onMouseDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onMouseDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  const { data: items = [], isLoading } = useQuery({
    queryKey: ['notifications-popover'],
    queryFn: () => getNotificationsFn!(false, 8),
    enabled: open && canFetchNotifications,
    staleTime: 15_000,
  });

  const markOneMutation = useMutation({
    mutationFn: (id: string) => markAsReadFn!(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['notifications'] });
      queryClient.invalidateQueries({ queryKey: ['notifications-popover'] });
      queryClient.invalidateQueries({ queryKey: ['notification-count'] });
    },
  });

  const markAllMutation = useMutation({
    mutationFn: () => markAllReadFn!(),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['notifications'] });
      queryClient.invalidateQueries({ queryKey: ['notifications-popover'] });
      queryClient.invalidateQueries({ queryKey: ['notification-count'] });
    },
  });

  const handleBellClick = (e: React.MouseEvent<HTMLAnchorElement>) => {
    if (!isDesktop || isOnNotificationsRoute) return;
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
    e.preventDefault();
    setOpen((prev) => !prev);
  };

  const handleSelectItem = (item: Notification) => {
    if (!item.is_read && canMarkRead) {
      markOneMutation.mutate(item.id);
    }
    const target = notificationTarget(item, canOpenApprovals, hasEmployee);
    setOpen(false);
    navigate(target ?? notificationsHref);
  };

  const hasUnread = unreadCount > 0;

  return (
    <div ref={containerRef} className="relative">
      <Link
        to={notificationsHref}
        onClick={handleBellClick}
        aria-label={t('nav.portal.notifications')}
        title={t('nav.portal.notifications')}
        aria-expanded={isDesktop && !isOnNotificationsRoute ? open : undefined}
        className={`relative min-h-11 min-w-11 md:min-h-8 md:min-w-8 md:h-8 md:w-8 inline-flex items-center justify-center rounded-md transition-all-fast ${
          isOnNotificationsRoute || open
            ? 'bg-[var(--surface-subtle)] text-[var(--foreground)] border border-[var(--border)]'
            : 'text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)]'
        }`}
      >
        <Bell className={bellClassName} aria-hidden="true" />
        {hasUnread && (
          <span
            className={`${badgeClassName} min-w-[15px] h-[15px] px-1 text-[9px] font-semibold bg-red-600 text-white rounded-full flex items-center justify-center leading-none tabular-nums`}
          >
            {unreadCount > 99 ? '99+' : unreadCount}
          </span>
        )}
      </Link>

      {open && (
        <div
          role="dialog"
          aria-label={t('ux.notificationsPopover.recentTitle')}
          className="animate-drop-in absolute right-0 mt-1.5 w-[min(22rem,calc(100vw-2rem))] rounded-lg border border-[var(--border)] bg-[var(--card)] shadow-lg z-40 overflow-hidden"
        >
          <div className="flex items-center justify-between gap-2 px-3.5 py-2.5 border-b border-[var(--border)]">
            <p className="text-xs font-semibold text-[var(--foreground)]">
              {t('ux.notificationsPopover.recentTitle')}
            </p>
            {hasUnread && canMarkAllRead && (
              <button
                type="button"
                disabled={markAllMutation.isPending}
                onClick={() => markAllMutation.mutate()}
                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-1)] hover:underline disabled:opacity-50"
              >
                <CheckCheck className="w-3.5 h-3.5" aria-hidden="true" />
                {t('portal.notifications.markAllRead')}
              </button>
            )}
          </div>

          <div className="max-h-80 overflow-y-auto divide-y divide-[var(--border)] scrollbar-thin">
            {isLoading ? (
              <div className="p-3.5 space-y-2.5" role="status" aria-busy="true">
                <span className="sr-only">{t('common.loading')}</span>
                <Skeleton className="h-4 w-3/4" />
                <Skeleton className="h-3 w-full" />
                <Skeleton className="h-4 w-2/3 mt-2" />
              </div>
            ) : items.length === 0 ? (
              <div className="py-8 px-4 text-center text-xs text-[var(--muted-foreground)]">
                {t('ux.notificationsPopover.empty')}
              </div>
            ) : (
              items.map((item) => {
                const formatted = formatNotification(item, t);
                return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => handleSelectItem(item)}
                  className={`w-full text-left px-3.5 py-2.5 flex items-start gap-2.5 transition-colors hover:bg-[var(--surface-subtle)] ${
                    !item.is_read ? 'bg-[var(--accent-soft)]' : ''
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`mt-1.5 h-2 w-2 rounded-full shrink-0 ${
                      item.is_read ? 'bg-transparent' : 'bg-[var(--accent-1)]'
                    }`}
                  />
                  <div className="min-w-0 flex-1">
                    <p
                      className={`text-xs truncate ${
                        item.is_read
                          ? 'text-[var(--muted-foreground)] font-medium'
                          : 'text-[var(--foreground)] font-semibold'
                      }`}
                    >
                      {formatted.title}
                    </p>
                    <p className="text-[11px] text-[var(--muted-foreground)] line-clamp-2 mt-0.5">
                      {formatted.message}
                    </p>
                    <p className="text-[10px] text-[var(--subtle-foreground)] mt-1 tabular-nums">
                      {formatDateTime(item.created_at)}
                    </p>
                  </div>
                </button>
                );
              })
            )}
          </div>

          <div className="border-t border-[var(--border)] bg-[var(--surface-subtle)]/60">
            <Link
              to={notificationsHref}
              onClick={() => setOpen(false)}
              className="block w-full py-2.5 px-3.5 text-center text-xs font-medium text-[var(--accent-1)] hover:bg-[var(--surface-subtle)] transition-colors"
            >
              {t('ux.notificationsPopover.viewAll')}
            </Link>
          </div>
        </div>
      )}
    </div>
  );
}
