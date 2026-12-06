import { useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Coffee, Loader2, Play, Square } from 'lucide-react';
import { endBreak, getCurrentBreaks, startBreak, type BreakType } from '@/api/attendance';
import { formatZonedTime } from '@/lib/attendance';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

function formatElapsed(startedIso: string, nowMs: number): string {
  const diffSec = Math.max(0, Math.floor((nowMs - new Date(startedIso).getTime()) / 1000));
  const mins = Math.floor(diffSec / 60);
  const secs = diffSec % 60;
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

function durationMinutes(startedIso: string, endedIso: string): number {
  return Math.max(
    0,
    Math.round((new Date(endedIso).getTime() - new Date(startedIso).getTime()) / 60_000),
  );
}

export function PortalBreakCard({
  hasOpenShift,
  timeZone,
}: {
  hasOpenShift: boolean;
  timeZone: string;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [breakType, setBreakType] = useState<BreakType>('lunch');
  const [notes, setNotes] = useState('');
  const [nowMs, setNowMs] = useState(() => Date.now());

  const breaksQuery = useQuery({
    queryKey: ['attendance-breaks-current'],
    queryFn: getCurrentBreaks,
    enabled: hasOpenShift,
  });

  const openBreak = breaksQuery.data?.open_break ?? null;

  useEffect(() => {
    if (!openBreak) return;
    setNowMs(Date.now());
    const id = window.setInterval(() => setNowMs(Date.now()), 1_000);
    return () => window.clearInterval(id);
  }, [openBreak]);

  const startM = useMutation({
    mutationFn: () => startBreak({ break_type: breakType, notes: notes.trim() || undefined }),
    onSuccess: () => {
      setNotes('');
      void queryClient.invalidateQueries({ queryKey: ['attendance-breaks-current'] });
      toast.success(t('portal.myAttendance.breaks.started'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const endM = useMutation({
    mutationFn: endBreak,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['attendance-breaks-current'] });
      toast.success(t('portal.myAttendance.breaks.ended'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  if (!hasOpenShift || !breaksQuery.data?.attendance_record_id) {
    return null;
  }

  const loggedBreaks = breaksQuery.data?.breaks ?? [];

  return (
    <section className="card space-y-4" aria-labelledby="portal-breaks-heading">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Coffee className="w-4 h-4 text-[var(--accent-1)]" aria-hidden="true" />
          <h2 id="portal-breaks-heading" className="font-semibold text-sm text-[var(--foreground)]">
            {t('portal.myAttendance.breaks.title')}
          </h2>
        </div>
        {openBreak && (
          <span className="inline-flex items-center gap-1.5 rounded-full bg-amber-50 dark:bg-amber-500/15 px-2.5 py-0.5 text-xs font-semibold text-amber-700 dark:text-amber-300 tabular-nums">
            {t(`portal.myAttendance.breaks.types.${openBreak.break_type}`, {
              defaultValue: openBreak.break_type,
            })}{' '}
            · {formatElapsed(openBreak.started_at, nowMs)}
          </span>
        )}
      </div>

      {openBreak ? (
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-xl border border-amber-200 dark:border-amber-500/30 bg-amber-50/70 dark:bg-amber-500/10 p-3">
          <div className="text-xs text-amber-900 dark:text-amber-200">
            {t('portal.myAttendance.breaks.activeSince', {
              time: formatZonedTime(openBreak.started_at, timeZone),
            })}
            {openBreak.notes ? ` · ${openBreak.notes}` : ''}
          </div>
          <button
            type="button"
            disabled={endM.isPending}
            onClick={() => endM.mutate()}
            className="btn-primary text-xs bg-amber-600 hover:bg-amber-700 text-white shrink-0"
          >
            {endM.isPending ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Square className="w-3.5 h-3.5" aria-hidden="true" />
            )}
            {t('portal.myAttendance.breaks.endButton')}
          </button>
        </div>
      ) : (
        <div className="flex flex-col sm:flex-row gap-2.5">
          <select
            aria-label={t('portal.myAttendance.breaks.typeLabel')}
            value={breakType}
            onChange={(e) => setBreakType(e.target.value as BreakType)}
            className="form-input sm:w-40 text-sm"
          >
            <option value="lunch">{t('portal.myAttendance.breaks.types.lunch')}</option>
            <option value="prayer">{t('portal.myAttendance.breaks.types.prayer')}</option>
            <option value="rest">{t('portal.myAttendance.breaks.types.rest')}</option>
            <option value="other">{t('portal.myAttendance.breaks.types.other')}</option>
          </select>
          <input
            type="text"
            maxLength={200}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder={t('portal.myAttendance.breaks.notesPlaceholder')}
            aria-label={t('portal.myAttendance.breaks.notesPlaceholder')}
            className="form-input flex-1 text-sm"
          />
          <button
            type="button"
            disabled={startM.isPending}
            onClick={() => startM.mutate()}
            className="btn-secondary !py-2 text-xs shrink-0"
          >
            {startM.isPending ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Play className="w-3.5 h-3.5" aria-hidden="true" />
            )}
            {t('portal.myAttendance.breaks.startButton')}
          </button>
        </div>
      )}

      {loggedBreaks.length > 0 && (
        <div className="divide-y divide-[var(--border)] border-t border-[var(--border)] pt-2">
          {loggedBreaks.map((brk) => (
            <div key={brk.id} className="py-2 flex items-center justify-between gap-2 text-xs">
              <div className="min-w-0">
                <span className="font-medium text-[var(--foreground)]">
                  {t(`portal.myAttendance.breaks.types.${brk.break_type}`, {
                    defaultValue: brk.break_type,
                  })}
                </span>
                {brk.notes && (
                  <span className="text-[var(--muted-foreground)]"> · {brk.notes}</span>
                )}
              </div>
              <div className="text-[var(--muted-foreground)] tabular-nums shrink-0">
                {formatZonedTime(brk.started_at, timeZone)}
                {brk.ended_at
                  ? ` – ${formatZonedTime(brk.ended_at, timeZone)} (${t('portal.myAttendance.breaks.minutesCount', { count: durationMinutes(brk.started_at, brk.ended_at) })})`
                  : ` – ${t('portal.myAttendance.inProgress')}`}
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
