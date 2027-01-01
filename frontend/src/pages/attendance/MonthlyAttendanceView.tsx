import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import {
  AlertCircle,
  ArrowLeft,
  CalendarDays,
  ChevronLeft,
  ChevronRight,
  Download,
  Loader2,
} from 'lucide-react';
import {
  downloadMonthlyAttendanceXlsx,
  getAttendanceSummary,
  getMonthlyAttendance,
  getMyMonthlyAttendance,
  type MonthlyAttendanceDay,
  type MonthlyDayStatus,
} from '@/api/attendance';
import { EmptyState } from '@/components/ui/EmptyState';
import { Skeleton } from '@/components/ui/Skeleton';
import { getErrorMessage } from '@/lib/utils';

function currentMonth(): string {
  const d = new Date();
  return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0');
}

function shiftMonth(month: string, delta: number): string {
  const [y, m] = month.split('-').map(Number);
  const d = new Date(y, m - 1 + delta, 1);
  return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0');
}

const BADGE: Record<MonthlyDayStatus, string> = {
  present: 'badge badge-success',
  late: 'badge badge-warning',
  half_day: 'badge badge-info',
  early_leave: 'badge badge-warning',
  absent: 'badge badge-danger',
  rest: 'badge badge-neutral',
  leave: 'badge badge-info',
  holiday: 'badge badge-info',
  auto_closed: 'badge badge-danger',
  open: 'badge badge-warning',
};

function useWeekdayLabel() {
  const { i18n } = useTranslation();
  return useMemo(() => {
    const fmt = new Intl.DateTimeFormat(i18n.language, { weekday: 'short', timeZone: 'UTC' });
    // 2023-01-01 was a Sunday.
    return (weekday: number) => fmt.format(new Date(Date.UTC(2023, 0, 1 + weekday)));
  }, [i18n.language]);
}

function shiftLabel(d: MonthlyAttendanceDay, t: (k: string) => string): string {
  const src = t('attendance.monthly.shift.' + d.shift_source);
  if (d.shift_start && d.shift_end) return src + ' ' + d.shift_start + '–' + d.shift_end;
  return src;
}

function StatusBadges({ day }: { day: MonthlyAttendanceDay }) {
  const { t } = useTranslation();
  if (day.statuses.length === 0) {
    return <span className="text-[var(--subtle-foreground)]">—</span>;
  }
  return (
    <div className="flex flex-wrap gap-1">
      {day.statuses.map((s) => (
        <span
          key={s}
          className={BADGE[s] ?? 'badge badge-neutral'}
          title={
            s === 'leave' && day.leave_type
              ? day.leave_type
              : s === 'holiday' && day.holiday_name
                ? day.holiday_name
                : undefined
          }
        >
          {t('attendance.monthly.status.' + s)}
        </span>
      ))}
    </div>
  );
}

function DayCard({ day }: { day: MonthlyAttendanceDay }) {
  const { t } = useTranslation();
  const weekday = useWeekdayLabel();
  const weekend = day.weekday === 0 || day.weekday === 6;
  return (
    <li className="px-4 py-3" data-testid="monthly-day-card">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="font-medium text-[var(--foreground)] tabular-nums">
            {day.date.slice(5).replace('-', '/')}{' '}
            <span
              className={
                weekend ? 'text-red-600 dark:text-red-400' : 'text-[var(--muted-foreground)]'
              }
            >
              {weekday(day.weekday)}
            </span>
          </p>
          <p className="text-xs text-[var(--muted-foreground)] truncate">{shiftLabel(day, t)}</p>
        </div>
        <StatusBadges day={day} />
      </div>
      {(day.check_in || day.check_out || day.hours_worked) && (
        <div className="mt-2 grid grid-cols-3 gap-2 text-center">
          {[
            [t('attendance.records.checkIn'), day.check_in ?? '—'],
            [t('attendance.records.checkOut'), day.check_out ?? '—'],
            [
              t('attendance.summary.hours'),
              day.hours_worked != null ? Number(day.hours_worked).toFixed(1) : '—',
            ],
          ].map(([label, value]) => (
            <div key={label} className="rounded-lg bg-[var(--surface-subtle)] px-2 py-1">
              <p className="text-sm font-semibold tabular-nums text-[var(--foreground)]">{value}</p>
              <p className="text-[11px] text-[var(--muted-foreground)]">{label}</p>
            </div>
          ))}
        </div>
      )}
    </li>
  );
}

export function MonthlyAttendanceView({
  employeeId,
  initialMonth,
  self = false,
  canExport = true,
  onBack,
}: {
  /** Required unless self mode (the signed-in employee's own month). */
  employeeId?: string;
  initialMonth?: string;
  self?: boolean;
  canExport?: boolean;
  onBack?: () => void;
}) {
  const { t } = useTranslation();
  const weekday = useWeekdayLabel();
  const [month, setMonth] = useState(initialMonth ?? currentMonth());
  const [employee, setEmployee] = useState(employeeId ?? '');
  const [exporting, setExporting] = useState(false);
  const [exportError, setExportError] = useState('');

  // Staff picker options: everyone the Summary tab lists for this month.
  const [y, m] = month.split('-').map(Number);
  const monthEnd =
    y && m ? month + '-' + String(new Date(y, m, 0).getDate()).padStart(2, '0') : month + '-28';
  const staff = useQuery({
    queryKey: ['attendance-summary', { date_from: month + '-01', date_to: monthEnd }],
    queryFn: () => getAttendanceSummary({ date_from: month + '-01', date_to: monthEnd }),
    enabled: !self,
    placeholderData: keepPreviousData,
  });

  const { data, isLoading, isError, refetch, isFetching } = useQuery({
    queryKey: ['attendance-monthly', self ? 'me' : employee, month],
    queryFn: () => (self ? getMyMonthlyAttendance(month) : getMonthlyAttendance(employee, month)),
    enabled: self || Boolean(employee),
    placeholderData: keepPreviousData,
  });

  const totals = data?.totals;
  const totalItems = totals
    ? [
        { label: t('attendance.monthly.totals.daysWorked'), value: String(totals.days_worked) },
        { label: t('attendance.summary.hours'), value: Number(totals.total_hours).toFixed(1) },
        {
          label: t('attendance.summary.overtime'),
          value: Number(totals.overtime_hours).toFixed(1),
        },
        { label: t('attendance.stats.late'), value: String(totals.late_days) },
        { label: t('attendance.stats.earlyLeave'), value: String(totals.early_leave_days) },
        { label: t('attendance.monthly.status.absent'), value: String(totals.absent_days) },
        { label: t('attendance.summary.autoClosed'), value: String(totals.auto_closed_days) },
      ]
    : [];

  return (
    <div className="card !p-0 overflow-hidden" data-testid="monthly-attendance-view">
      <div className="p-4 sm:p-5 border-b border-[var(--border)] space-y-3">
        <div className="flex items-center gap-2">
          {onBack && (
            <button
              type="button"
              onClick={onBack}
              className="btn-secondary !px-2.5 min-h-11 sm:min-h-9"
              aria-label={t('attendance.monthly.back')}
            >
              <ArrowLeft className="w-4 h-4" aria-hidden="true" />
              <span className="hidden sm:inline">{t('attendance.monthly.back')}</span>
            </button>
          )}
          <h3 className="flex items-center gap-2 text-sm font-semibold text-[var(--foreground)]">
            <CalendarDays className="w-4 h-4 text-[var(--muted-foreground)]" aria-hidden="true" />
            {t('attendance.monthly.title')}
          </h3>
          {canExport && (self || employee) && (
            <button
              type="button"
              onClick={async () => {
                setExporting(true);
                setExportError('');
                try {
                  await downloadMonthlyAttendanceXlsx(month, self ? undefined : employee);
                } catch (e) {
                  setExportError(getErrorMessage(e, t('attendance.page.exportFailed')));
                } finally {
                  setExporting(false);
                }
              }}
              disabled={exporting}
              className="btn-secondary ml-auto min-h-11 sm:min-h-9"
            >
              {exporting ? (
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
              ) : (
                <Download className="w-4 h-4" aria-hidden="true" />
              )}
              {t('attendance.monthly.export')}
            </button>
          )}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          {!self && (
            <label className="flex flex-col gap-1 min-w-0">
              <span className="form-label mb-0">{t('common.employee')}</span>
              <select
                value={employee}
                onChange={(e) => setEmployee(e.target.value)}
                aria-label={t('common.employee')}
                className="form-input w-full min-w-0"
              >
                <option value="">{t('attendance.monthly.pickEmployee')}</option>
                {(staff.data ?? []).map((s) => (
                  <option key={s.employee_id} value={s.employee_id}>
                    {s.full_name} ({s.employee_number})
                  </option>
                ))}
              </select>
            </label>
          )}
          <div className="flex flex-col gap-1 min-w-0">
            <span className="form-label mb-0">{t('attendance.monthly.month')}</span>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => setMonth((p) => shiftMonth(p, -1))}
                aria-label={t('attendance.monthly.prevMonth')}
                className="btn-secondary !px-2.5 min-h-11 sm:min-h-9"
              >
                <ChevronLeft className="w-4 h-4" aria-hidden="true" />
              </button>
              <input
                type="month"
                value={month}
                onChange={(e) => e.target.value && setMonth(e.target.value)}
                aria-label={t('attendance.monthly.month')}
                className="form-input w-full min-w-0 tabular-nums"
              />
              <button
                type="button"
                onClick={() => setMonth((p) => shiftMonth(p, 1))}
                aria-label={t('attendance.monthly.nextMonth')}
                className="btn-secondary !px-2.5 min-h-11 sm:min-h-9"
              >
                <ChevronRight className="w-4 h-4" aria-hidden="true" />
              </button>
            </div>
          </div>
        </div>
        {data && (
          <p className="text-sm text-[var(--muted-foreground)]">
            <span className="font-medium text-[var(--foreground)]">{data.full_name}</span> ·{' '}
            {data.employee_number}
            {data.department ? ' · ' + data.department : ''} · {data.month}
          </p>
        )}
      </div>

      {exportError && (
        <p
          role="alert"
          className="px-5 py-2 text-sm text-red-600 dark:text-red-400 flex items-center gap-1.5"
        >
          <AlertCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" /> {exportError}
        </p>
      )}

      {!self && !employee ? (
        <EmptyState icon={CalendarDays} title={t('attendance.monthly.pickEmployee')} />
      ) : isLoading ? (
        <div
          role="status"
          aria-busy="true"
          aria-label={t('common.loading')}
          className="p-4 space-y-3"
        >
          {[0, 1, 2, 3].map((i) => (
            <Skeleton key={i} className="h-12 w-full rounded-xl" />
          ))}
        </div>
      ) : isError || !data ? (
        <EmptyState
          icon={AlertCircle}
          title={t('attendance.monthly.loadFailed')}
          action={
            <button type="button" onClick={() => refetch()} className="btn-primary">
              {t('common.retry')}
            </button>
          }
        />
      ) : (
        <div className={isFetching ? 'opacity-75 transition-opacity' : undefined}>
          {/* Day cards on phones, a table from lg up. */}
          <ul className="divide-y divide-[var(--border)] lg:hidden">
            {data.days.map((d) => (
              <DayCard key={d.date} day={d} />
            ))}
          </ul>
          <div className="hidden lg:block overflow-x-auto">
            <table className="data-table">
              <thead>
                <tr>
                  {[
                    t('attendance.monthly.date'),
                    t('attendance.monthly.shiftCol'),
                    t('attendance.records.checkIn'),
                    t('attendance.records.checkOut'),
                    t('attendance.summary.hours'),
                    t('attendance.summary.overtime'),
                    t('attendance.monthly.statusCol'),
                  ].map((h) => (
                    <th key={h}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {data.days.map((d) => (
                  <tr key={d.date}>
                    <td className="tabular-nums whitespace-nowrap">
                      {d.date}{' '}
                      <span className="text-[var(--muted-foreground)]">{weekday(d.weekday)}</span>
                    </td>
                    <td className="text-[var(--muted-foreground)] whitespace-nowrap">
                      {shiftLabel(d, t)}
                    </td>
                    <td className="tabular-nums">{d.check_in ?? '—'}</td>
                    <td className="tabular-nums">{d.check_out ?? '—'}</td>
                    <td className="tabular-nums">
                      {d.hours_worked != null ? Number(d.hours_worked).toFixed(1) : '—'}
                    </td>
                    <td className="tabular-nums">
                      {d.overtime_hours != null && Number(d.overtime_hours) > 0
                        ? Number(d.overtime_hours).toFixed(1)
                        : '—'}
                    </td>
                    <td>
                      <StatusBadges day={d} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <div className="border-t border-[var(--border)] p-4 sm:p-5" data-testid="monthly-totals">
            <p className="text-sm font-semibold text-[var(--foreground)] mb-2">
              {t('attendance.monthly.totals.title')}
            </p>
            <div className="grid grid-cols-4 sm:grid-cols-7 gap-2">
              {totalItems.map((c) => (
                <div
                  key={c.label}
                  className="rounded-lg bg-[var(--surface-subtle)] px-2 py-1.5 text-center"
                >
                  <p className="text-base font-semibold tabular-nums text-[var(--foreground)]">
                    {c.value}
                  </p>
                  <p className="text-[11px] text-[var(--muted-foreground)]">{c.label}</p>
                </div>
              ))}
            </div>
            <p className="mt-2 text-xs text-[var(--muted-foreground)]">
              {t('attendance.monthly.totals.note')}
            </p>
          </div>
        </div>
      )}
    </div>
  );
}
