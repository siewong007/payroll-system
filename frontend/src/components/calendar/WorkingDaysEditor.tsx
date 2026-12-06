import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { getWorkingDays, updateWorkingDays } from '@/api/calendar';
import { weekdayName } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

import {
  ALL_SEVEN_DAYS,
  DAY_INDICES,
  DISPLAY_ORDER,
  SUN_THU_WEEKDAYS,
  WEEKDAYS_ONLY,
  workingPattern,
} from '@/components/calendar/workingDays';

function samePattern(a: boolean[], b: boolean[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

export function WorkingDaysEditor({
  canManage,
  variant = 'card',
}: {
  canManage: boolean;
  variant?: 'card' | 'plain';
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();

  const {
    data: days = [],
    isLoading,
    isError,
    error,
    refetch,
  } = useQuery({
    queryKey: ['working-days'],
    queryFn: getWorkingDays,
  });

  const mutation = useMutation({
    mutationFn: updateWorkingDays,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['working-days'] });
      void queryClient.invalidateQueries({ queryKey: ['month-calendar'] });
      void queryClient.invalidateQueries({ queryKey: ['portal-working-day-config'] });
      void queryClient.invalidateQueries({ queryKey: ['portal-working-days'] });
      toast.success(t('calendar.workingDaysSaved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('calendar.workingDaysSaveFailed'))),
  });

  const pattern = workingPattern(days);
  const isAllSeven = samePattern(pattern, ALL_SEVEN_DAYS);
  const isWeekdaysOnly = samePattern(pattern, WEEKDAYS_ONLY);
  const isSunThu = samePattern(pattern, SUN_THU_WEEKDAYS);

  const save = (next: boolean[]) => {
    if (!canManage || mutation.isPending) return;
    mutation.mutate({
      days: DAY_INDICES.map((dow) => ({ day_of_week: dow, is_working_day: next[dow] })),
    });
  };

  const toggle = (dow: number) => {
    const next = [...pattern];
    next[dow] = !next[dow];
    save(next);
  };

  const body = isLoading ? (
    <div className="flex justify-center py-8">
      <div className="spinner" />
    </div>
  ) : isError ? (
    <div className="flex flex-col items-center justify-center gap-3 py-8 text-center">
      <AlertCircle className="w-8 h-8 text-red-500" aria-hidden="true" />
      <p className="text-sm text-gray-600 dark:text-slate-300">
        {getErrorMessage(error, t('calendar.loadFailed'))}
      </p>
      <button type="button" onClick={() => void refetch()} className="btn-secondary !py-1.5">
        <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
        {t('common.retry')}
      </button>
    </div>
  ) : (
    <div className="space-y-4">
      {canManage && (
        <div className="flex flex-col sm:flex-row gap-2">
          <button
            type="button"
            aria-pressed={isAllSeven}
            disabled={mutation.isPending || isAllSeven}
            onClick={() => save(ALL_SEVEN_DAYS)}
            className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 justify-center"
          >
            {t('calendar.allSevenDays')}
          </button>
          <button
            type="button"
            aria-pressed={isWeekdaysOnly}
            disabled={mutation.isPending || isWeekdaysOnly}
            onClick={() => save(WEEKDAYS_ONLY)}
            className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 justify-center"
          >
            {t('calendar.weekdaysOnly')}
          </button>
          <button
            type="button"
            aria-pressed={isSunThu}
            disabled={mutation.isPending || isSunThu}
            onClick={() => save(SUN_THU_WEEKDAYS)}
            className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 justify-center"
          >
            {t('calendar.sunThuWeekdays')}
          </button>
        </div>
      )}

      <div className="grid grid-cols-2 sm:grid-cols-4 xl:grid-cols-7 gap-3">
        {DISPLAY_ORDER.map((dow) => {
          const isWorking = pattern[dow];
          const cardStyle = isWorking
            ? 'border-black dark:border-slate-200 bg-gray-900 dark:bg-slate-100 text-white dark:text-slate-900'
            : 'border-gray-200 dark:border-slate-700 bg-white dark:bg-slate-900 text-gray-500 dark:text-slate-400';
          const inner = (
            <>
              <div className="text-sm font-semibold">{weekdayName(dow)}</div>
              <div className="text-xs mt-1">
                {isWorking ? t('calendar.working') : t('calendar.off')}
              </div>
            </>
          );
          if (!canManage) {
            return (
              <div key={dow} className={`p-4 rounded-xl border-2 text-center ${cardStyle}`}>
                {inner}
              </div>
            );
          }
          return (
            <button
              type="button"
              key={dow}
              aria-pressed={isWorking}
              aria-label={t('calendar.toggleDay', { day: weekdayName(dow, 'long') })}
              disabled={mutation.isPending}
              onClick={() => toggle(dow)}
              className={`min-h-11 p-4 rounded-xl border-2 text-center transition-all disabled:opacity-60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] focus-visible:ring-offset-1 ${cardStyle} ${
                !isWorking ? 'hover:border-gray-300 dark:hover:border-slate-600' : ''
              }`}
            >
              {inner}
            </button>
          );
        })}
      </div>

      {isAllSeven && (
        <div className="rounded-lg border border-amber-200 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 px-3 py-2.5 text-sm text-amber-900 dark:text-amber-200 space-y-1.5">
          <p>{t('calendar.hotelRestDaysHint')}</p>
          <p>{t('calendar.hotelPayrollHint')}</p>
          <p>{t('calendar.hotelAutoAbsentHint')}</p>
        </div>
      )}
    </div>
  );

  if (variant === 'plain') {
    return (
      <div>
        <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-2">
          {t('calendar.workingDaysTitle')}
        </h2>
        <p className="text-xs text-gray-500 dark:text-slate-400 mb-6">
          {t('calendar.workingDaysDescription')}
        </p>
        {body}
      </div>
    );
  }

  return (
    <div className="card !p-0 overflow-hidden">
      <div className="p-5 sm:p-6 border-b border-gray-100 dark:border-slate-800">
        <h2 className="font-semibold text-gray-900 dark:text-slate-100">
          {t('calendar.workingDaysTitle')}
        </h2>
        <p className="mt-1 text-sm text-gray-500 dark:text-slate-400">
          {t('calendar.workingDaysDescription')}
        </p>
      </div>
      <div className="p-5 sm:p-6">{body}</div>
    </div>
  );
}
