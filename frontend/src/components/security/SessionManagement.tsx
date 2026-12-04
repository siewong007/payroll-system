import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Globe, Laptop, Loader2, LogOut, Monitor, ShieldCheck, Smartphone, Tablet } from 'lucide-react';
import {
  getSessions,
  revokeOtherSessions,
  revokeSession,
  type UserSession,
} from '@/api/sessions';
import { deviceLabel, parseUserAgent } from '@/lib/userAgent';
import { formatDate, formatRelativeTime, getErrorMessage } from '@/lib/utils';
import { Modal } from '@/components/ui/Modal';

const DEVICE_ICONS = { desktop: Monitor, mobile: Smartphone, tablet: Tablet, unknown: Globe } as const;

function lastActive(session: UserSession, t: (key: string) => string): string {
  if (Date.now() - new Date(session.last_seen_at).getTime() < 120_000) return t('auth.sessions.activeNow');
  return formatRelativeTime(session.last_seen_at);
}

export function SessionManagement() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [confirmingOthers, setConfirmingOthers] = useState(false);
  const [modalError, setModalError] = useState('');
  const [revokingId, setRevokingId] = useState<string | null>(null);
  const [error, setError] = useState('');
  const { data: sessions = [], isLoading } = useQuery({ queryKey: ['sessions'], queryFn: getSessions });
  const invalidate = () => queryClient.invalidateQueries({ queryKey: ['sessions'] });
  const revoke = useMutation({
    mutationFn: revokeSession,
    onMutate: (id) => {
      setError('');
      setRevokingId(id);
    },
    onSuccess: invalidate,
    onError: (err) => setError(getErrorMessage(err, t('common.error'))),
    onSettled: () => setRevokingId(null),
  });
  const revokeOthers = useMutation({
    mutationFn: revokeOtherSessions,
    onMutate: () => setModalError(''),
    onSuccess: () => {
      setConfirmingOthers(false);
      setModalError('');
      invalidate();
    },
    onError: (err) => setModalError(getErrorMessage(err, t('common.error'))),
  });
  const otherSessions = sessions.filter((session) => !session.current);

  return (
    <section className="card">
      <div className="section-header">
        <div className="flex items-center gap-2">
          <ShieldCheck className="w-4 h-4 text-gray-400 dark:text-slate-400" />
          <span className="section-title">{t('auth.sessions.title')}</span>
        </div>
        {otherSessions.length > 0 && (
          <button
            type="button"
            onClick={() => {
              setModalError('');
              setConfirmingOthers(true);
            }}
            className="ml-auto min-h-11 sm:min-h-9 px-2 -mr-2 text-sm font-medium text-red-600 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300"
          >
            {t('auth.sessions.signOutOthers')}
          </button>
        )}
      </div>

      <p className="text-sm text-[var(--muted-foreground)] mb-4">
        {t('auth.sessions.description')}
      </p>

      {error && (
        <div role="alert" className="mb-4 bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 text-red-700 dark:text-red-300 text-sm px-4 py-3 rounded-xl">
          {error}
        </div>
      )}

      {isLoading ? (
        <div className="space-y-3" aria-hidden>
          {[0, 1].map((i) => (
            <div key={i} className="flex items-center gap-3 py-2">
              <div className="w-9 h-9 rounded-xl bg-[var(--surface-subtle)] shrink-0" />
              <div className="flex-1 min-w-0 space-y-2">
                <div className="h-3 w-40 max-w-full rounded bg-[var(--surface-subtle)]" />
                <div className="h-2.5 w-3/4 max-w-56 rounded bg-[var(--surface-subtle)]" />
              </div>
            </div>
          ))}
        </div>
      ) : sessions.length === 0 ? (
        <p className="py-3 text-sm text-[var(--muted-foreground)]">{t('auth.sessions.empty')}</p>
      ) : (
        <div className="divide-y divide-[var(--border)]">
          {sessions.map((session) => {
            const parsed = parseUserAgent(session.user_agent);
            const Icon = session.current ? Laptop : DEVICE_ICONS[parsed.deviceType];
            const isRowBusy = revokingId === session.id;
            return (
              <div key={session.id} className="py-4 flex items-center gap-3">
                <div className="w-8 h-8 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] flex items-center justify-center shrink-0">
                  <Icon className="w-4 h-4 text-[var(--muted-foreground)]" />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap gap-2 items-center">
                    <span className="text-[13px] font-medium text-[var(--foreground)]">{deviceLabel(parsed)}</span>
                    {session.current && (
                      <span className="badge badge-approved inline-flex items-center gap-1.5">
                        <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" aria-hidden="true" /> {t('auth.sessions.thisDevice')}
                      </span>
                    )}
                  </div>
                  <p className="text-xs text-[var(--muted-foreground)] mt-1 break-words">
                    {session.ip_address ?? t('auth.sessions.ipUnknown')} · {t('auth.sessions.signedIn', { date: formatDate(session.created_at) })} · {lastActive(session, t)}
                  </p>
                </div>
                {!session.current && (
                  <button
                    type="button"
                    aria-label={t('auth.sessions.signOutDevice')}
                    onClick={() => revoke.mutate(session.id)}
                    disabled={isRowBusy}
                    className="min-h-11 min-w-11 inline-flex items-center justify-center text-[var(--muted-foreground)] hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 rounded-lg transition-all-fast disabled:opacity-50"
                  >
                    {isRowBusy ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <LogOut className="w-4 h-4" />}
                  </button>
                )}
              </div>
            );
          })}
        </div>
      )}

      <Modal
        open={confirmingOthers}
        onClose={() => {
          setModalError('');
          setConfirmingOthers(false);
        }}
        title={t('auth.sessions.signOutTitle')}
        maxWidth="max-w-md"
        footer={
          <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
            <button
              type="button"
              className="btn-secondary w-full sm:w-auto"
              onClick={() => {
                setModalError('');
                setConfirmingOthers(false);
              }}
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              onClick={() => revokeOthers.mutate()}
              disabled={revokeOthers.isPending}
              className="btn-danger w-full sm:w-auto"
            >
              {revokeOthers.isPending
                ? t('auth.sessions.signingOut')
                : t('auth.sessions.signOutSubmit', { count: otherSessions.length })}
            </button>
          </div>
        }
      >
        <div className="space-y-3">
          {modalError && (
            <div role="alert" className="bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 text-red-700 dark:text-red-300 text-sm px-3.5 py-2.5 rounded-lg">
              {modalError}
            </div>
          )}
          <p className="text-sm text-[var(--muted-foreground)]">
            {t('auth.sessions.signOutBody', { count: otherSessions.length })}
          </p>
        </div>
      </Modal>
    </section>
  );
}
