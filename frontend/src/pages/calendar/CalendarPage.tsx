import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, CalendarDays, ChevronLeft, ChevronRight, Download, Loader2, Plus } from 'lucide-react';
import { getHolidays, createHoliday, updateHoliday, deleteHoliday, getWorkingDays, getMonthCalendar } from '@/api/calendar';
import { WorkingDaysEditor } from '@/components/calendar/WorkingDaysEditor';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import { formatDateLong, monthName, weekdayName } from '@/lib/format';
import type { CalendarLeaveOverlay, Holiday, CreateHolidayRequest, UpdateHolidayRequest } from '@/types';
import { HolidayModal } from './HolidayModal';
import { ImportIcsModal } from './ImportIcsModal';
import { DAY_INDICES, holidayChipClass, holidayDotClass, parseYmd } from './calendarUtils';

export function CalendarPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const { can } = usePermissions();
  const canManageCalendar = can('manage_calendar');

  const now = new Date();
  const [selectedYear, setSelectedYear] = useState(now.getFullYear());
  const [selectedMonth, setSelectedMonth] = useState(now.getMonth() + 1);
  const [selectedDay, setSelectedDay] = useState<number | null>(now.getDate());
  const [showHolidayModal, setShowHolidayModal] = useState(false);
  const [showImportModal, setShowImportModal] = useState(false);
  const [editingHoliday, setEditingHoliday] = useState<Holiday | null>(null);
  const [deletingHolidayId, setDeletingHolidayId] = useState<string | null>(null);
  const [recurringPrompt, setRecurringPrompt] = useState<
    | { kind: 'edit'; holiday: Holiday; data: Partial<CreateHolidayRequest> }
    | { kind: 'delete'; holiday: Holiday }
    | null
  >(null);
  const [activeTab, setActiveTab] = useState<'calendar' | 'holidays' | 'working-days'>('calendar');
  const isCurrentMonth = selectedYear === now.getFullYear() && selectedMonth === now.getMonth() + 1;
  const queryClient = useQueryClient();

  const {
    data: holidays = [],
    isLoading: loadingHolidays,
    isError: holidaysError,
    error: holidaysErrorObj,
    refetch: refetchHolidays,
  } = useQuery({
    queryKey: ['holidays', selectedYear],
    queryFn: () => getHolidays(selectedYear),
  });

  const { data: workingDays = [] } = useQuery({
    queryKey: ['working-days'],
    queryFn: getWorkingDays,
  });

  const {
    data: monthCal,
    isLoading: loadingMonthCal,
    isFetching: fetchingMonthCal,
    isError: monthCalError,
    error: monthCalErrorObj,
    refetch: refetchMonthCal,
  } = useQuery({
    queryKey: ['month-calendar', selectedYear, selectedMonth],
    queryFn: () => getMonthCalendar(selectedYear, selectedMonth),
    placeholderData: keepPreviousData,
  });

  const createMutation = useMutation({
    mutationFn: createHoliday,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['holidays'] });
      queryClient.invalidateQueries({ queryKey: ['portal-holidays'] });
      queryClient.invalidateQueries({ queryKey: ['month-calendar'] });
      setShowHolidayModal(false);
      toast.success(t('calendar.holidaySaved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('calendar.holidaySaveFailed'))),
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: UpdateHolidayRequest }) =>
      updateHoliday(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['holidays'] });
      queryClient.invalidateQueries({ queryKey: ['portal-holidays'] });
      queryClient.invalidateQueries({ queryKey: ['month-calendar'] });
      setShowHolidayModal(false);
      setEditingHoliday(null);
      setRecurringPrompt(null);
      toast.success(t('calendar.holidaySaved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('calendar.holidaySaveFailed'))),
  });

  const deleteMutation = useMutation({
    mutationFn: ({
      id,
      scope,
      occurrence_year,
    }: {
      id: string;
      scope?: 'all' | 'this_year';
      occurrence_year?: number;
    }) => deleteHoliday(id, scope ? { scope, occurrence_year } : undefined),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['holidays'] });
      queryClient.invalidateQueries({ queryKey: ['portal-holidays'] });
      queryClient.invalidateQueries({ queryKey: ['month-calendar'] });
      setRecurringPrompt(null);
      toast.success(t('calendar.holidayDeleted'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('calendar.holidayDeleteFailed'))),
    onSettled: () => setDeletingHolidayId(null),
  });

  const holidayMap = useMemo(() => {
    const map = new Map<number, Holiday[]>();
    const source = monthCal?.holidays ?? holidays.filter((h) => {
      const parsed = parseYmd(h.date);
      return parsed?.month === selectedMonth && parsed?.year === selectedYear;
    });
    source.forEach((h) => {
      const parsed = parseYmd(h.date);
      if (!parsed) return;
      const existing = map.get(parsed.day);
      if (existing) existing.push(h);
      else map.set(parsed.day, [h]);
    });
    return map;
  }, [holidays, monthCal?.holidays, selectedMonth, selectedYear]);

  const leaveMap = useMemo(() => {
    const map = new Map<number, CalendarLeaveOverlay[]>();
    const leaves = monthCal?.leaves ?? [];
    const daysInMonth = new Date(selectedYear, selectedMonth, 0).getDate();
    for (const leave of leaves) {
      for (let day = 1; day <= daysInMonth; day++) {
        const ymd = `${selectedYear}-${String(selectedMonth).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
        if (ymd >= leave.start_date && ymd <= leave.end_date) {
          const existing = map.get(day);
          if (existing) existing.push(leave);
          else map.set(day, [leave]);
        }
      }
    }
    return map;
  }, [monthCal?.leaves, selectedMonth, selectedYear]);

  const isWorkingDay = (dow: number) => {
    const config = workingDays.find((d) => d.day_of_week === dow);
    return config ? config.is_working_day : dow >= 1 && dow <= 5;
  };

  const yearOptions = useMemo(
    () => Array.from({ length: 7 }, (_, idx) => selectedYear - 3 + idx),
    [selectedYear],
  );

  const selectedDayHolidays = selectedDay ? (holidayMap.get(selectedDay) ?? []) : [];
  const selectedDayLeaves = selectedDay ? (leaveMap.get(selectedDay) ?? []) : [];

  const handlePrevMonth = () => {
    setSelectedDay(null);
    if (selectedMonth === 1) {
      setSelectedMonth(12);
      setSelectedYear((y) => y - 1);
    } else {
      setSelectedMonth((m) => m - 1);
    }
  };

  const handleNextMonth = () => {
    setSelectedDay(null);
    if (selectedMonth === 12) {
      setSelectedMonth(1);
      setSelectedYear((y) => y + 1);
    } else {
      setSelectedMonth((m) => m + 1);
    }
  };

  const handleGoToday = () => {
    const today = new Date();
    setSelectedYear(today.getFullYear());
    setSelectedMonth(today.getMonth() + 1);
    setSelectedDay(today.getDate());
  };

  // Calendar grid
  const renderCalendarGrid = () => {
    const firstDay = new Date(selectedYear, selectedMonth - 1, 1);
    const lastDay = new Date(selectedYear, selectedMonth, 0);
    const startDow = firstDay.getDay();
    const daysInMonth = lastDay.getDate();

    const cells = [];
    for (let i = 0; i < startDow; i++) {
      cells.push(
        <div
          key={`empty-${i}`}
          className="min-h-12 lg:h-24 bg-gray-50 dark:bg-slate-800/40 border border-gray-100 dark:border-slate-800"
        />,
      );
    }
    for (let day = 1; day <= daysInMonth; day++) {
      const dow = (startDow + day - 1) % 7;
      const dayHolidays = holidayMap.get(day) || [];
      const dayLeaves = leaveMap.get(day) || [];
      const isOff = !isWorkingDay(dow);
      const isToday =
        day === now.getDate() &&
        selectedMonth === now.getMonth() + 1 &&
        selectedYear === now.getFullYear();
      const isSelected = selectedDay === day;

      cells.push(
        <button
          type="button"
          key={day}
          onClick={() => setSelectedDay(day)}
          aria-pressed={isSelected}
          aria-label={formatDateLong(new Date(selectedYear, selectedMonth - 1, day))}
          className={`min-h-12 lg:h-24 text-left align-top border border-[var(--border)] p-1 lg:p-1.5 overflow-hidden flex flex-col justify-between lg:justify-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] focus-visible:ring-inset ${
            isSelected
              ? 'bg-[var(--accent-soft)] ring-1 ring-[var(--accent-1)] ring-inset'
              : isOff
                ? 'bg-[var(--surface-subtle)]'
                : 'bg-[var(--card)] hover:bg-[var(--surface-subtle)]/70'
          }`}
        >
          <div
            className={`text-xs font-medium leading-none tabular-nums ${
              isToday
                ? 'inline-flex h-6 w-6 items-center justify-center rounded-full bg-[var(--accent-1)] text-white font-semibold'
                : isOff
                  ? 'text-[var(--muted-foreground)]'
                  : 'text-[var(--foreground)]'
            }`}
          >
            {day}
          </div>

          {/* Mobile & portrait-tablet dot indicators */}
          {dayHolidays.length > 0 && (
            <div className="flex lg:hidden flex-wrap items-center gap-0.5 mt-1" aria-hidden="true">
              {dayHolidays.slice(0, 3).map((h) => (
                <span key={h.id} className={`w-1.5 h-1.5 rounded-full ${holidayDotClass(h.holiday_type)}`} />
              ))}
              {dayHolidays.length > 3 && (
                <span className="text-[9px] text-gray-500 dark:text-slate-400 leading-none tabular-nums">+{dayHolidays.length - 3}</span>
              )}
            </div>
          )}

          {/* Desktop holiday chips */}
          <div className="hidden lg:block mt-1 space-y-0.5 w-full overflow-hidden">
            {dayHolidays.slice(0, 2).map((h) => (
              <div
                key={h.id}
                className={`text-[10px] px-1 py-0.5 rounded truncate ${holidayChipClass(h.holiday_type)}`}
                title={h.name}
              >
                {h.name}
              </div>
            ))}
            {dayHolidays.length > 2 && (
              <div className="text-[10px] text-gray-500 dark:text-slate-400 px-1 truncate tabular-nums">
                {t('calendar.moreCount', { count: dayHolidays.length - 2 })}
              </div>
            )}
            {dayLeaves.length > 0 && (
              <div
                className="text-[10px] px-1 py-0.5 rounded truncate bg-teal-50 dark:bg-teal-500/15 text-teal-700 dark:text-teal-300"
                title={dayLeaves.map((l) => `${l.employee_name} (${l.leave_type_name})`).join(', ')}
              >
                {t('calendar.leaveCount', { count: dayLeaves.length })}
              </div>
            )}
          </div>
        </button>,
      );
    }

    const totalSlots = Math.ceil((startDow + daysInMonth) / 7) * 7;
    for (let i = startDow + daysInMonth; i < totalSlots; i++) {
      cells.push(
        <div
          key={`trailing-${i}`}
          className="min-h-12 lg:h-24 bg-gray-50 dark:bg-slate-800/40 border border-gray-100 dark:border-slate-800"
        />,
      );
    }

    return (
      <div className="grid grid-cols-7 gap-0 rounded-xl overflow-hidden border border-gray-200 dark:border-slate-800">
        {DAY_INDICES.map((dow) => (
          <div key={dow} className="text-center text-[11px] sm:text-xs font-medium text-gray-500 dark:text-slate-400 py-2 bg-gray-50 dark:bg-slate-800/80 border-b border-gray-200 dark:border-slate-800 truncate px-0.5">
            <span className="lg:hidden">{weekdayName(dow, 'short')}</span>
            <span className="hidden lg:inline">{weekdayName(dow)}</span>
          </div>
        ))}
        {cells}
      </div>
    );
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('calendar.title')}
        subtitle={t('calendar.subtitle')}
        actions={
          canManageCalendar ? (
            <div className="grid grid-cols-2 sm:flex sm:flex-row gap-2 w-full sm:w-auto">
              <button
                type="button"
                onClick={() => setShowImportModal(true)}
                className="btn-secondary w-full sm:w-auto"
              >
                <Download className="w-4 h-4 shrink-0" aria-hidden="true" />
                <span className="truncate">{t('calendar.importGoogle')}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setEditingHoliday(null);
                  createMutation.reset();
                  updateMutation.reset();
                  setShowHolidayModal(true);
                }}
                className="btn-primary w-full sm:w-auto"
              >
                <Plus className="w-4 h-4 shrink-0" aria-hidden="true" />
                <span className="truncate">{t('calendar.addHoliday')}</span>
              </button>
            </div>
          ) : undefined
        }
      />

      {/* Tabs */}
      <div
        role="tablist"
        aria-label={t('calendar.title')}
        className="grid grid-cols-3 sm:inline-flex gap-1 bg-gray-100 dark:bg-slate-800/70 p-1 rounded-xl w-full sm:w-fit"
      >
        {(['calendar', 'holidays', 'working-days'] as const).map((tab) => (
          <button
            type="button"
            role="tab"
            key={tab}
            aria-selected={activeTab === tab}
            onClick={() => setActiveTab(tab)}
            className={`min-h-11 sm:min-h-9 px-2 sm:px-4 py-2 rounded-lg text-xs sm:text-sm font-medium text-center leading-tight transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
              activeTab === tab
                ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                : 'text-gray-600 dark:text-slate-400 hover:text-gray-900 dark:hover:text-slate-200'
            }`}
          >
            {t(`calendar.tabs.${tab === 'working-days' ? 'workingDays' : tab}`)}
          </button>
        ))}
      </div>

      {activeTab === 'calendar' && (
        <div className="card p-2 sm:p-6">
          {loadingMonthCal && !monthCal ? (
            <div role="status" aria-label={t('common.loading')} className="space-y-4">
              <div className="flex items-center justify-between gap-2">
                <Skeleton className="h-9 w-9 rounded-lg" />
                <Skeleton className="h-6 w-40" />
                <Skeleton className="h-9 w-9 rounded-lg" />
              </div>
              <div className="grid grid-cols-7 gap-2">
                {Array.from({ length: 35 }).map((_, idx) => (
                  <Skeleton key={idx} className="h-12 lg:h-24 w-full rounded-lg" />
                ))}
              </div>
            </div>
          ) : monthCalError ? (
            <EmptyState
              icon={AlertTriangle}
              title={t('calendar.loadFailed')}
              description={getErrorMessage(monthCalErrorObj, t('calendar.loadFailed'))}
              action={
                <button type="button" onClick={() => refetchMonthCal()} className="btn-primary">
                  {t('common.retry')}
                </button>
              }
            />
          ) : (
            <>
              {/* Month Navigation */}
              <div className="grid grid-cols-[44px_minmax(0,1fr)_44px] items-center gap-2 mb-4">
                <button
                  type="button"
                  onClick={handlePrevMonth}
                  aria-label={t('calendar.previousMonth')}
                  title={t('calendar.previousMonth')}
                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-lg border border-gray-200 dark:border-slate-700 text-gray-700 dark:text-slate-200 hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] shrink-0"
                >
                  <ChevronLeft className="w-4 h-4" aria-hidden="true" />
                </button>
                <div className="text-center min-w-0 flex-1">
                  <div className="flex items-center justify-center gap-2 flex-wrap">
                    <h2 className="text-lg font-semibold text-gray-900 dark:text-slate-100 tabular-nums">
                      {monthName(selectedMonth)} {selectedYear}
                    </h2>
                    {!isCurrentMonth && (
                      <button
                        type="button"
                        onClick={handleGoToday}
                        className="min-h-11 sm:min-h-7 px-2.5 py-1 text-xs font-medium rounded-lg border border-gray-200 dark:border-slate-700 text-gray-700 dark:text-slate-200 hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                      >
                        {t('common.today')}
                      </button>
                    )}
                  </div>
                  {monthCal && (
                    <p className="text-xs sm:text-sm text-gray-500 dark:text-slate-400 tabular-nums">
                      {t('calendar.workingDaysCount', { count: monthCal.working_days })} &middot; {t('calendar.holidaysCount', { count: monthCal.holidays.length })}
                    </p>
                  )}
                </div>
                <button
                  type="button"
                  onClick={handleNextMonth}
                  aria-label={t('calendar.nextMonth')}
                  title={t('calendar.nextMonth')}
                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-lg border border-gray-200 dark:border-slate-700 text-gray-700 dark:text-slate-200 hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] shrink-0"
                >
                  <ChevronRight className="w-4 h-4" aria-hidden="true" />
                </button>
              </div>

              <div className={fetchingMonthCal ? 'opacity-70 transition-opacity' : undefined}>
                {renderCalendarGrid()}
              </div>

              {/* Selected day agenda */}
              {selectedDay !== null && (
                <div className="mt-4 rounded-xl border border-gray-200 dark:border-slate-800 bg-gray-50 dark:bg-slate-800/50 p-4">
                  <div className="flex flex-wrap items-center justify-between gap-2 mb-2">
                    <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100 tabular-nums">
                      {formatDateLong(new Date(selectedYear, selectedMonth - 1, selectedDay))}
                    </h3>
                    <div className="flex items-center gap-2">
                      {(() => {
                        const dow = new Date(selectedYear, selectedMonth - 1, selectedDay).getDay();
                        const working = isWorkingDay(dow);
                        return (
                          <span className={`text-xs px-2 py-0.5 rounded-full font-medium ${
                            working
                              ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300'
                              : 'bg-gray-200 text-gray-700 dark:bg-slate-700 dark:text-slate-300'
                          }`}>
                            {working ? t('calendar.working') : t('calendar.nonWorkingDay')}
                          </span>
                        );
                      })()}
                      {canManageCalendar && (
                        <button
                          type="button"
                          onClick={() => {
                            setEditingHoliday(null);
                            createMutation.reset();
                            updateMutation.reset();
                            setShowHolidayModal(true);
                          }}
                          className="btn-secondary min-h-11 sm:min-h-8 !py-1 !px-2.5 text-xs"
                        >
                          <Plus className="w-3.5 h-3.5" aria-hidden="true" />
                          {t('calendar.addHoliday')}
                        </button>
                      )}
                    </div>
                  </div>
                  {selectedDayHolidays.length === 0 ? (
                    <p className="text-xs text-gray-500 dark:text-slate-400">
                      {t('calendar.noDayHolidays')}
                    </p>
                  ) : (
                    <div className="space-y-2">
                      {selectedDayHolidays.map((h) => (
                        <div key={h.id} className="flex items-start justify-between gap-3 rounded-lg bg-white dark:bg-slate-900 border border-gray-200 dark:border-slate-800 px-3 py-2">
                          <div className="min-w-0">
                            <p className="text-sm font-medium text-gray-900 dark:text-slate-100 break-words">{h.name}</p>
                            <div className="flex flex-wrap items-center gap-2 mt-0.5">
                              <span className={`text-[10px] px-1.5 py-0.5 rounded-full font-medium ${holidayChipClass(h.holiday_type)}`}>
                                {t(`enums.holidayType.${h.holiday_type}`, { defaultValue: h.holiday_type })}
                              </span>
                              {h.state && <span className="text-xs text-gray-500 dark:text-slate-400">{h.state}</span>}
                            </div>
                          </div>
                          {canManageCalendar && (
                            <button
                              type="button"
                              onClick={() => {
                                setEditingHoliday(h);
                                createMutation.reset();
                                updateMutation.reset();
                                setShowHolidayModal(true);
                              }}
                              className="min-h-11 sm:min-h-8 text-xs font-medium text-gray-600 dark:text-slate-300 hover:text-black dark:hover:text-white px-3 py-1 rounded-lg hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                            >
                              {t('common.edit')}
                            </button>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                  {selectedDayLeaves.length > 0 && (
                    <div className="mt-3 pt-3 border-t border-gray-200 dark:border-slate-700 space-y-1.5">
                      <p className="text-xs font-semibold text-gray-600 dark:text-slate-300 uppercase tracking-wider">
                        {t('calendar.approvedLeaves')}
                      </p>
                      {selectedDayLeaves.map((leave) => (
                        <div
                          key={leave.id}
                          className="flex items-center justify-between gap-2 text-xs rounded-lg bg-teal-50/70 dark:bg-teal-500/10 border border-teal-100 dark:border-teal-500/20 px-3 py-1.5"
                        >
                          <span className="font-medium text-gray-900 dark:text-slate-100 truncate">
                            {leave.employee_name}
                          </span>
                          <span className="text-teal-700 dark:text-teal-300 shrink-0">
                            {leave.leave_type_name}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {/* Legend */}
              <div className="flex flex-wrap gap-3 sm:gap-4 mt-4 text-xs text-gray-500 dark:text-slate-400">
                <span className="flex items-center gap-1.5">
                  <span className="w-3 h-3 rounded bg-red-100 dark:bg-red-500/30 border border-red-200 dark:border-red-500/40" aria-hidden="true" /> {t('enums.holidayType.public_holiday')}
                </span>
                <span className="flex items-center gap-1.5">
                  <span className="w-3 h-3 rounded bg-blue-100 dark:bg-blue-500/30 border border-blue-200 dark:border-blue-500/40" aria-hidden="true" /> {t('enums.holidayType.company_holiday')}
                </span>
                <span className="flex items-center gap-1.5">
                  <span className="w-3 h-3 rounded bg-green-100 dark:bg-emerald-500/30 border border-green-200 dark:border-emerald-500/40" aria-hidden="true" /> {t('enums.holidayType.replacement_leave')}
                </span>
                <span className="flex items-center gap-1.5">
                  <span className="w-3 h-3 rounded bg-yellow-100 dark:bg-amber-500/30 border border-amber-300 dark:border-amber-500/40" aria-hidden="true" /> {t('enums.holidayType.state_holiday')}
                </span>
                <span className="flex items-center gap-1.5">
                  <span className="w-3 h-3 rounded bg-gray-100 dark:bg-slate-800 border border-gray-200 dark:border-slate-700" aria-hidden="true" /> {t('calendar.nonWorkingDay')}
                </span>
              </div>
            </>
          )}
        </div>
      )}

      {activeTab === 'holidays' && (
        <div className="card !p-0 overflow-hidden">
          <div className="p-4 border-b border-gray-100 dark:border-slate-800 flex items-center gap-3">
            <label htmlFor="calendar-holiday-year" className="text-sm font-medium text-gray-700 dark:text-slate-300">
              {t('common.year')}:
            </label>
            <select
              id="calendar-holiday-year"
              aria-label={t('common.year')}
              value={selectedYear}
              onChange={(e) => {
                const nextYear = Number(e.target.value);
                setSelectedYear(nextYear);
                setSelectedDay((prev) =>
                  prev !== null ? Math.min(prev, new Date(nextYear, selectedMonth, 0).getDate()) : null,
                );
              }}
              className="form-input !w-auto min-h-11 sm:min-h-9 py-1.5 tabular-nums"
            >
              {yearOptions.map((y) => (
                <option key={y} value={y}>{y}</option>
              ))}
            </select>
          </div>
          {loadingHolidays ? (
            <div role="status" aria-label={t('common.loading')} className="p-4 sm:p-6 space-y-3">
              {[0, 1, 2, 3].map((idx) => (
                <Skeleton key={idx} className="h-14 w-full rounded-xl" />
              ))}
            </div>
          ) : holidaysError ? (
            <div className="p-6">
              <EmptyState
                icon={AlertTriangle}
                title={t('calendar.loadFailed')}
                description={getErrorMessage(holidaysErrorObj, t('calendar.loadFailed'))}
                action={
                  <button type="button" onClick={() => refetchHolidays()} className="btn-primary">
                    {t('common.retry')}
                  </button>
                }
              />
            </div>
          ) : holidays.length === 0 ? (
            <div className="p-6">
              <EmptyState
                icon={CalendarDays}
                title={t('calendar.noHolidays', { year: selectedYear })}
                action={
                  canManageCalendar ? (
                    <button
                      type="button"
                      onClick={() => {
                        setEditingHoliday(null);
                        createMutation.reset();
                        updateMutation.reset();
                        setShowHolidayModal(true);
                      }}
                      className="btn-primary"
                    >
                      <Plus className="w-4 h-4" aria-hidden="true" />
                      {t('calendar.addHoliday')}
                    </button>
                  ) : undefined
                }
              />
            </div>
          ) : (
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              {holidays.map((h) => {
                const parsed = parseYmd(h.date);
                const isDeletingRow = deletingHolidayId === h.id && deleteMutation.isPending;
                return (
                  <div key={h.id} className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3 px-4 sm:px-6 py-4">
                    <div className="flex items-center gap-4 min-w-0">
                      <div className="text-center min-w-[50px] shrink-0">
                        <div className="text-xs text-gray-500 dark:text-slate-400 uppercase">
                          {parsed ? monthName(parsed.month, 'short') : '\u2014'}
                        </div>
                        <div className="text-xl font-bold text-gray-900 dark:text-slate-100 tabular-nums">
                          {parsed ? parsed.day : '\u2014'}
                        </div>
                      </div>
                      <div className="min-w-0">
                        <p className="text-sm font-medium text-gray-900 dark:text-slate-100 break-words">{h.name}</p>
                        <div className="flex flex-wrap items-center gap-2 mt-0.5">
                          <span className={`text-[10px] px-2 py-0.5 rounded-full font-medium ${holidayChipClass(h.holiday_type)}`}>
                            {t(`enums.holidayType.${h.holiday_type}`, { defaultValue: h.holiday_type })}
                          </span>
                          {h.is_recurring && (
                            <span className="text-[11px] text-gray-500 dark:text-slate-400">{t('calendar.recurring')}</span>
                          )}
                          {h.state && (
                            <span className="text-[11px] text-gray-500 dark:text-slate-400">{h.state}</span>
                          )}
                        </div>
                      </div>
                    </div>
                    {canManageCalendar && (
                      <div className="flex items-center gap-2 self-end sm:self-center shrink-0">
                        <button
                          type="button"
                          onClick={() => {
                            setEditingHoliday(h);
                            createMutation.reset();
                            updateMutation.reset();
                            setShowHolidayModal(true);
                          }}
                          className="min-h-11 sm:min-h-8 px-3 py-1.5 text-xs font-medium text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-white rounded-lg hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {t('common.edit')}
                        </button>
                        <button
                          type="button"
                          disabled={isDeletingRow}
                          onClick={async () => {
                            if (h.is_recurring) {
                              setRecurringPrompt({ kind: 'delete', holiday: h });
                              return;
                            }
                            const ok = await confirmDialog({
                              description: t('calendar.deleteConfirm', { name: h.name }),
                              variant: 'danger',
                            });
                            if (ok) {
                              setDeletingHolidayId(h.id);
                              deleteMutation.mutate({ id: h.id });
                            }
                          }}
                          className="min-h-11 sm:min-h-8 px-3 py-1.5 text-xs font-medium text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 rounded-lg disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] inline-flex items-center gap-1.5"
                        >
                          {isDeletingRow && <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />}
                          {isDeletingRow ? t('common.deleting') : t('common.delete')}
                        </button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {activeTab === 'working-days' && (
        <div className="card p-5 sm:p-6">
          <WorkingDaysEditor canManage={canManageCalendar} variant="plain" />
        </div>
      )}

      {/* Holiday Create/Edit Modal */}
      <HolidayModal
        open={showHolidayModal}
        holiday={editingHoliday}
        defaultDate={
          selectedDay !== null
            ? `${selectedYear}-${String(selectedMonth).padStart(2, '0')}-${String(selectedDay).padStart(2, '0')}`
            : ''
        }
        onClose={() => {
          setShowHolidayModal(false);
          setEditingHoliday(null);
        }}
        onSave={(data) => {
          if (editingHoliday) {
            if (editingHoliday.is_recurring) {
              setRecurringPrompt({ kind: 'edit', holiday: editingHoliday, data });
            } else {
              updateMutation.mutate({ id: editingHoliday.id, data });
            }
          } else {
            createMutation.mutate(data as CreateHolidayRequest);
          }
        }}
        isLoading={createMutation.isPending || updateMutation.isPending}
        serverError={
          editingHoliday
            ? updateMutation.isError
              ? getErrorMessage(updateMutation.error, t('calendar.holidaySaveFailed'))
              : ''
            : createMutation.isError
              ? getErrorMessage(createMutation.error, t('calendar.holidaySaveFailed'))
              : ''
        }
      />

      {/* Google Calendar Import Modal */}
      <ImportIcsModal
        open={showImportModal}
        onClose={() => setShowImportModal(false)}
        onSuccess={() => {
          queryClient.invalidateQueries({ queryKey: ['holidays'] });
          queryClient.invalidateQueries({ queryKey: ['portal-holidays'] });
          queryClient.invalidateQueries({ queryKey: ['month-calendar'] });
        }}
      />

      {recurringPrompt && (
        <Modal
          open
          onClose={() => setRecurringPrompt(null)}
          title={t('calendar.recurringScopeTitle')}
          maxWidth="max-w-md"
        >
          <div className="space-y-4">
            <p className="text-sm text-gray-600 dark:text-slate-300">
              {t('calendar.recurringScopeBody', {
                name: recurringPrompt.holiday.name,
                year: selectedYear,
              })}
            </p>
            <div className="flex flex-col sm:flex-row justify-end gap-2">
              <button
                type="button"
                onClick={() => setRecurringPrompt(null)}
                className="btn-secondary"
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                disabled={updateMutation.isPending || deleteMutation.isPending}
                onClick={() => {
                  if (recurringPrompt.kind === 'edit') {
                    updateMutation.mutate({
                      id: recurringPrompt.holiday.id,
                      data: {
                        ...recurringPrompt.data,
                        scope: 'this_year',
                        occurrence_year: selectedYear,
                      },
                    });
                  } else {
                    setDeletingHolidayId(recurringPrompt.holiday.id);
                    deleteMutation.mutate({
                      id: recurringPrompt.holiday.id,
                      scope: 'this_year',
                      occurrence_year: selectedYear,
                    });
                  }
                }}
                className="btn-secondary"
              >
                {t('calendar.thisYearOnly', { year: selectedYear })}
              </button>
              <button
                type="button"
                disabled={updateMutation.isPending || deleteMutation.isPending}
                onClick={() => {
                  if (recurringPrompt.kind === 'edit') {
                    updateMutation.mutate({
                      id: recurringPrompt.holiday.id,
                      data: { ...recurringPrompt.data, scope: 'all' },
                    });
                  } else {
                    setDeletingHolidayId(recurringPrompt.holiday.id);
                    deleteMutation.mutate({
                      id: recurringPrompt.holiday.id,
                      scope: 'all',
                    });
                  }
                }}
                className="btn-primary"
              >
                {t('calendar.allYears')}
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
