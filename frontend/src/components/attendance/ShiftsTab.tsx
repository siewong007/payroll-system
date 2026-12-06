import { BulkShiftModal } from './BulkShiftModal';
import { RosterImportModal } from './RosterImportModal';
import { ShiftCellMenu } from './ShiftCellMenu';
import { ShiftSwapsPanel } from './ShiftSwapsPanel';
import {
  FIRST_ROSTER_DATE,
  LAST_ROSTER_DATE,
  addDays,
  mondayOf,
  validRosterDate,
} from './shiftDraft';
import { useCallback, useEffect, useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  AlertTriangle,
  CalendarClock,
  Copy,
  Loader2,
  Moon,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  X,
} from 'lucide-react';
import {
  copyPreviousWeek,
  createShiftTemplate,
  deleteEmployeeShiftVersion,
  deleteShiftTemplate,
  getEmployeeShifts,
  getShiftOverview,
  getWeekRoster,
  hhmm,
  isOvernight,
  listShiftTemplates,
  saveEmployeeShifts,
  updateShiftTemplate,
  type DailyCoverageSummary,
  type EmployeeShiftDetail,
  type EmployeeShiftOverview,
  type ShiftComplianceWarning,
  type ShiftDayMode,
  type ShiftTemplate,
  type ScheduleVersion,
  type WeekRosterEmployee,
} from '@/api/shifts';
import { Modal } from '@/components/ui/Modal';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { FormField } from '@/components/ui/FormField';
import { useToast } from '@/lib/toast';
import { useConfirm } from '@/lib/confirm';
import { formatDateDayMonth, formatDateMedium, formatDateWeekday, weekdayName } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';
import { useMediaQuery } from '@/hooks/useMediaQuery';

/** Monday-first display order; values are JS day-of-week (0 = Sunday). */
const WEEK_ORDER = [1, 2, 3, 4, 5, 6, 0];

/** Rows saved before shift versioning carry this effective date (migration 1046). */
const LEGACY_EFFECTIVE_FROM = '1970-01-01';

const OFF_ONCE_BADGE =
  'bg-amber-50 text-amber-900 border border-amber-200 dark:bg-amber-500/15 dark:text-amber-200 dark:border-amber-500/30';

const MODE_BADGE: Record<ShiftDayMode, string> = {
  work: 'bg-indigo-50 text-indigo-800 border border-indigo-200 dark:bg-indigo-500/12 dark:text-indigo-300 dark:border-indigo-500/25',
  open: 'bg-teal-50 text-teal-800 border border-teal-200 dark:bg-teal-900 dark:text-teal-200',
  off: 'bg-gray-100 text-gray-700 border border-gray-200 dark:bg-slate-800 dark:text-slate-300 dark:border-slate-700',
  default:
    'bg-emerald-50 text-emerald-800 border border-emerald-200 dark:bg-emerald-500/12 dark:text-emerald-300 dark:border-emerald-500/25',
};

function useShiftLabels() {
  const { t } = useTranslation();
  const timeRange = (start: string | null, end: string | null) => {
    if (!start || !end) return '';
    const range = `${hhmm(start)}–${hhmm(end)}`;
    return isOvernight(start, end) ? `${range} (${t('attendance.shifts.nextDay')})` : range;
  };
  const modeLabel = (mode: ShiftDayMode) =>
    mode === 'work'
      ? t('attendance.shifts.modeWork')
      : mode === 'off'
        ? t('attendance.shifts.modeOff')
        : mode === 'open'
          ? t('attendance.shifts.modeOpen')
          : t('attendance.shifts.modeDefault');
  return { timeRange, modeLabel };
}

// ─── Templates ────────────────────────────────────────────────────────────────

interface TemplateDraft {
  is_open: boolean;
  id?: string;
  name: string;
  start_time: string;
  end_time: string;
  grace_minutes: number;
  unpaid_break_minutes: number | null;
}

const EMPTY_TEMPLATE: TemplateDraft = {
  is_open: false,
  name: '',
  start_time: '09:00',
  end_time: '18:00',
  grace_minutes: 15,
  unpaid_break_minutes: null,
};

function TemplatesCard({
  templates,
  isLoading,
  isError,
  retry,
}: {
  templates: ShiftTemplate[];
  isLoading: boolean;
  isError: boolean;
  retry: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const { timeRange } = useShiftLabels();
  const [draft, setDraft] = useState<TemplateDraft | null>(null);

  const saveMut = useMutation({
    mutationFn: (d: TemplateDraft) => {
      const body = {
        name: d.name,
        is_open: d.is_open,
        start_time: d.start_time,
        end_time: d.end_time,
        grace_minutes: d.grace_minutes,
        unpaid_break_minutes: d.is_open ? null : d.unpaid_break_minutes,
      };
      return d.id ? updateShiftTemplate(d.id, body) : createShiftTemplate(body);
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['shift-templates'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      setDraft(null);
      toast.success(t('attendance.shifts.templates.saved'));
    },
    onError: (e) => toast.error(getErrorMessage(e, t('attendance.shifts.templates.saveFailed'))),
  });

  const deleteMut = useMutation({
    mutationFn: (id: string) => deleteShiftTemplate(id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['shift-templates'] });
      toast.success(t('attendance.shifts.templates.deleted'));
    },
    onError: (e) => toast.error(getErrorMessage(e, t('attendance.shifts.templates.deleteFailed'))),
  });

  const handleDelete = async (tpl: ShiftTemplate) => {
    const ok = await confirmDialog({
      description: t('attendance.shifts.templates.deleteConfirm', { name: tpl.name }),
      confirmLabel: t('common.delete'),
      variant: 'danger',
    });
    if (ok) deleteMut.mutate(tpl.id);
  };

  return (
    <div className="card !p-0 overflow-hidden">
      <div className="p-4 sm:p-5 border-b border-gray-100 dark:border-slate-800 flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="font-semibold text-gray-900 dark:text-slate-100">
            {t('attendance.shifts.templates.title')}
          </h2>
          <p className="text-sm text-gray-500 dark:text-slate-400">
            {t('attendance.shifts.templates.body')}
          </p>
        </div>
        {!draft && (
          <button
            type="button"
            onClick={() => setDraft({ ...EMPTY_TEMPLATE })}
            className="btn-secondary shrink-0 min-h-11 sm:min-h-9 !py-1.5"
          >
            <Plus className="w-4 h-4" aria-hidden="true" />
            {t('attendance.shifts.templates.add')}
          </button>
        )}
      </div>

      <div className="p-4 sm:p-5 space-y-3">
        {draft && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              saveMut.mutate(draft);
            }}
            className="rounded-lg border border-gray-200 dark:border-slate-700 p-3 space-y-3"
          >
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
              <div className="col-span-2 sm:col-span-1">
                <FormField label={t('attendance.shifts.templates.name')} required>
                  {(aria) => (
                    <input
                      {...aria}
                      required
                      maxLength={60}
                      value={draft.name}
                      onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                      className="form-input"
                    />
                  )}
                </FormField>
              </div>
              <label className="min-h-11 flex items-center gap-2 col-span-2 sm:col-span-1">
                <input
                  type="checkbox"
                  checked={draft.is_open}
                  onChange={(e) => setDraft({ ...draft, is_open: e.target.checked })}
                />
                {t('attendance.shifts.modeOpen')}
              </label>
              {!draft.is_open && (
                <>
                  <FormField label={t('attendance.shifts.editor.start')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="time"
                        required
                        value={draft.start_time}
                        onChange={(e) => setDraft({ ...draft, start_time: e.target.value })}
                        className="form-input w-full min-w-0 max-w-full"
                      />
                    )}
                  </FormField>
                  <FormField label={t('attendance.shifts.editor.end')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="time"
                        required
                        value={draft.end_time}
                        onChange={(e) => setDraft({ ...draft, end_time: e.target.value })}
                        className="form-input w-full min-w-0 max-w-full"
                      />
                    )}
                  </FormField>
                  <FormField label={t('attendance.shifts.editor.grace')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="number"
                        inputMode="numeric"
                        min={0}
                        max={120}
                        value={draft.grace_minutes}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            grace_minutes: Math.max(
                              0,
                              Math.min(120, parseInt(e.target.value, 10) || 0),
                            ),
                          })
                        }
                        className="form-input"
                      />
                    )}
                  </FormField>
                  <FormField label={t('attendance.shifts.templates.unpaidBreak')}>
                    {(aria) => (
                      <input
                        {...aria}
                        type="number"
                        inputMode="numeric"
                        min={0}
                        max={480}
                        placeholder={t('attendance.shifts.templates.breakDefaultPlaceholder')}
                        value={draft.unpaid_break_minutes ?? ''}
                        onChange={(e) => {
                          const raw = e.target.value.trim();
                          setDraft({
                            ...draft,
                            unpaid_break_minutes:
                              raw === ''
                                ? null
                                : Math.max(0, Math.min(480, parseInt(raw, 10) || 0)),
                          });
                        }}
                        className="form-input"
                      />
                    )}
                  </FormField>
                </>
              )}
            </div>
            {!draft.is_open && isOvernight(draft.start_time, draft.end_time) && (
              <p className="text-xs text-indigo-700 dark:text-indigo-300 flex items-center gap-1.5">
                <Moon className="w-3.5 h-3.5" aria-hidden="true" />
                {t('attendance.shifts.editor.overnightHint')}
              </p>
            )}
            <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
              <button
                type="button"
                onClick={() => setDraft(null)}
                disabled={saveMut.isPending}
                className="btn-secondary"
              >
                {t('common.cancel')}
              </button>
              <button type="submit" disabled={saveMut.isPending} className="btn-primary">
                {saveMut.isPending && (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                )}
                {saveMut.isPending ? t('common.saving') : t('common.save')}
              </button>
            </div>
          </form>
        )}

        {isLoading ? (
          <div className="flex justify-center py-4">
            <div className="spinner" />
          </div>
        ) : isError ? (
          <div className="flex flex-wrap items-center gap-3" role="alert">
            <p className="text-sm">{t('attendance.shifts.templates.loadFailed')}</p>
            <button type="button" onClick={retry} className="btn-secondary">
              {t('common.retry')}
            </button>
          </div>
        ) : templates.length === 0 ? (
          !draft && (
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('attendance.shifts.templates.empty')}
            </p>
          )
        ) : (
          <ul className="flex flex-wrap gap-2">
            {templates.map((tpl) => (
              <li
                key={tpl.id}
                className="flex flex-wrap sm:flex-nowrap items-center gap-1.5 rounded-2xl sm:rounded-full border border-gray-200 dark:border-slate-700 pl-3 pr-1.5 py-1 text-sm max-w-full"
              >
                <span className="font-medium text-gray-900 dark:text-slate-100">{tpl.name}</span>
                <span className="text-gray-500 dark:text-slate-400 whitespace-nowrap">
                  {tpl.is_open
                    ? t('attendance.shifts.modeOpen')
                    : timeRange(tpl.start_time, tpl.end_time)}
                </span>
                <button
                  type="button"
                  onClick={() =>
                    setDraft({
                      id: tpl.id,
                      is_open: tpl.is_open,
                      name: tpl.name,
                      start_time: hhmm(tpl.start_time),
                      end_time: hhmm(tpl.end_time),
                      grace_minutes: tpl.grace_minutes,
                      unpaid_break_minutes: tpl.unpaid_break_minutes ?? null,
                    })
                  }
                  aria-label={t('attendance.shifts.templates.editNamed', { name: tpl.name })}
                  className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-full hover:bg-gray-100 dark:hover:bg-slate-800 text-gray-500"
                >
                  <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  onClick={() => void handleDelete(tpl)}
                  aria-label={t('attendance.shifts.templates.deleteNamed', { name: tpl.name })}
                  className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-full hover:bg-red-50 dark:hover:bg-red-500/10 text-red-600"
                >
                  <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

// ─── Editor ───────────────────────────────────────────────────────────────────

interface DayDraft {
  day_of_week: number;
  mode: ShiftDayMode;
  start_time: string;
  end_time: string;
  grace_minutes: number;
  shift_template_id: string;
}

function versionOn(detail: EmployeeShiftDetail, date: string) {
  return detail.versions.find((version) => version.effective_from <= date);
}

function draftFromVersion(base?: ScheduleVersion): DayDraft[] {
  return Array.from({ length: 7 }, (_, dow) => {
    const day = base?.days.find((d) => d.day_of_week === dow);
    return {
      day_of_week: dow,
      mode: day?.mode ?? 'default',
      start_time: hhmm(day?.start_time) || '09:00',
      end_time: hhmm(day?.end_time) || '18:00',
      grace_minutes: day?.grace_minutes ?? 15,
      shift_template_id: day?.shift_template_id ?? '',
    };
  });
}

function ShiftEditorModal({
  employeeId,
  employeeName,
  viewedDate,
  templates,
  onClose,
}: {
  employeeId: string;
  employeeName: string;
  viewedDate: string;
  templates: ShiftTemplate[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const { timeRange, modeLabel } = useShiftLabels();

  const {
    data: detail,
    isLoading,
    isError,
    error,
    refetch,
  } = useQuery({
    queryKey: ['employee-shifts', employeeId],
    queryFn: () => getEmployeeShifts(employeeId),
  });

  const formId = useId();
  const [effectiveDate, setEffectiveDate] = useState(viewedDate);
  const [dayEdits, setDayEdits] = useState<Partial<Record<number, DayDraft>>>({});
  const baseVersion = detail ? versionOn(detail, effectiveDate || viewedDate) : undefined;
  const readOnly = !!detail && viewedDate < detail.today;
  const draft = detail
    ? {
        effectiveFrom: effectiveDate,
        days: draftFromVersion(baseVersion).map((day) => dayEdits[day.day_of_week] ?? day),
      }
    : null;
  const [quickTemplate, setQuickTemplate] = useState('');
  const [selectedDays, setSelectedDays] = useState<number[]>([]);
  const [reviewDraft, setReviewDraft] = useState<typeof draft>(null);
  const focusReview = useCallback((heading: HTMLHeadingElement | null) => {
    heading?.focus();
  }, []);
  const dirty = effectiveDate !== viewedDate || Object.keys(dayEdits).length > 0;

  const close = async () => {
    if (
      !dirty ||
      (await confirmDialog({
        description: t('attendance.shifts.editor.discard'),
        confirmLabel: t('common.discard'),
        variant: 'warning',
      }))
    )
      onClose();
  };

  const updateDay = (dow: number, patch: Partial<DayDraft>) => {
    if (!draft) return;
    setDayEdits((edits) => ({ ...edits, [dow]: { ...draft.days[dow], ...patch } }));
  };

  const applyTemplate = (dow: number, templateId: string) => {
    const tpl = templates.find((x) => x.id === templateId);
    if (!tpl) {
      updateDay(dow, { shift_template_id: '' });
      return;
    }
    updateDay(dow, {
      mode: tpl.is_open ? 'open' : 'work',
      shift_template_id: tpl.id,
      start_time: hhmm(tpl.start_time),
      end_time: hhmm(tpl.end_time),
      grace_minutes: tpl.grace_minutes,
    });
  };

  const applyQuickFill = () => {
    const tpl = templates.find((x) => x.id === quickTemplate);
    if (!draft || !tpl) return;
    const filled = selectedDays.map(
      (dow) =>
        [
          dow,
          {
            day_of_week: dow,
            mode: tpl.is_open ? ('open' as const) : ('work' as const),
            shift_template_id: tpl.id,
            start_time: hhmm(tpl.start_time),
            end_time: hhmm(tpl.end_time),
            grace_minutes: tpl.grace_minutes,
          },
        ] as const,
    );
    setDayEdits((edits) => ({ ...edits, ...Object.fromEntries(filled) }));
  };

  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: ['employee-shifts', employeeId] });
    void queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
    void queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
  };

  const saveMut = useMutation({
    mutationFn: () => {
      if (!reviewDraft) throw new Error('no reviewed draft');
      return saveEmployeeShifts(employeeId, {
        effective_from: reviewDraft.effectiveFrom,
        days: reviewDraft.days.map((d) =>
          d.mode === 'work'
            ? {
                day_of_week: d.day_of_week,
                mode: d.mode,
                start_time: d.start_time,
                end_time: d.end_time,
                grace_minutes: d.grace_minutes,
                shift_template_id: d.shift_template_id || null,
              }
            : {
                day_of_week: d.day_of_week,
                mode: d.mode,
                ...(d.mode === 'open' && d.shift_template_id
                  ? { shift_template_id: d.shift_template_id }
                  : {}),
              },
        ),
      });
    },
    onSuccess: () => {
      invalidate();
      toast.success(t('attendance.shifts.editor.saved'));
      onClose();
    },
  });

  const removeMut = useMutation({
    mutationFn: (from: string) => deleteEmployeeShiftVersion(employeeId, from),
    onSuccess: () => {
      invalidate();
      toast.success(t('attendance.shifts.editor.removed'));
    },
    onError: (e) => toast.error(getErrorMessage(e, t('attendance.shifts.editor.removeFailed'))),
  });

  const handleRemove = async (from: string) => {
    const ok = await confirmDialog({
      description: t('attendance.shifts.editor.removeConfirm', { date: formatDateMedium(from) }),
      confirmLabel: t('attendance.shifts.editor.remove'),
      variant: 'danger',
    });
    if (ok) removeMut.mutate(from);
  };

  const versionStatus = (from: string) => {
    if (!detail) return 'past';
    if (from > detail.today) return 'upcoming';
    if (from === detail.current_effective_from) return 'current';
    return 'past';
  };

  const busy = saveMut.isPending || removeMut.isPending;

  return (
    <Modal
      open
      onClose={() => {
        if (!busy) void close();
      }}
      title={t('attendance.shifts.editor.title', { name: employeeName })}
      maxWidth="max-w-3xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
          <button
            type="button"
            onClick={() => {
              if (reviewDraft) setReviewDraft(null);
              else void close();
            }}
            disabled={busy}
            className="btn-secondary"
          >
            {reviewDraft
              ? t('attendance.shifts.editor.backToEdit')
              : readOnly
                ? t('common.close')
                : t('common.cancel')}
          </button>
          {!readOnly &&
            (reviewDraft ? (
              <button
                type="button"
                onClick={() => saveMut.mutate()}
                disabled={busy || !draft || isError}
                className="btn-primary"
              >
                {saveMut.isPending ? t('common.saving') : t('attendance.shifts.editor.save')}
              </button>
            ) : (
              <button
                type="submit"
                form={formId}
                disabled={busy || !draft || isError}
                className="btn-primary"
              >
                {t('attendance.shifts.editor.review')}
              </button>
            ))}
        </div>
      }
    >
      {isLoading ? (
        <div className="flex justify-center py-10">
          <div className="spinner" />
        </div>
      ) : isError || !detail || !draft ? (
        <div className="flex flex-col items-center gap-3 py-8 text-center">
          <AlertCircle className="w-8 h-8 text-red-500" aria-hidden="true" />
          <p className="text-sm text-gray-600 dark:text-slate-300">
            {getErrorMessage(error, t('attendance.shifts.editor.loadFailed'))}
          </p>
          <button type="button" onClick={() => void refetch()} className="btn-secondary !py-1.5">
            <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
            {t('common.retry')}
          </button>
        </div>
      ) : (
        <div className="space-y-5">
          <p className="text-sm text-gray-600 dark:text-slate-300">
            {t('attendance.shifts.editor.viewing', { date: formatDateMedium(viewedDate) })}
            {' · '}
            {baseVersion
              ? baseVersion.effective_from === LEGACY_EFFECTIVE_FROM
                ? t('attendance.shifts.editor.fromStart')
                : t('attendance.shifts.editor.from', {
                    date: formatDateMedium(baseVersion.effective_from),
                  })
              : modeLabel('default')}
          </p>
          {reviewDraft || readOnly ? (
            <ShiftChangeReview
              detail={detail}
              draft={reviewDraft ?? draft}
              readOnly={readOnly}
              templates={templates}
              focusHeading={focusReview}
            />
          ) : (
            <form
              id={formId}
              onSubmit={(event) => {
                event.preventDefault();
                setReviewDraft(draft);
              }}
              className="space-y-5"
            >
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <FormField
                  label={t('attendance.shifts.editor.effectiveFrom')}
                  hint={t('attendance.shifts.editor.effectiveHint')}
                  required
                >
                  {(aria) => (
                    <input
                      {...aria}
                      type="date"
                      required
                      min={detail.today}
                      max={addDays(detail.today, 366)}
                      value={draft.effectiveFrom}
                      onChange={(e) => {
                        if (!e.target.value || validRosterDate(e.target.value))
                          setEffectiveDate(e.target.value);
                      }}
                      className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-9"
                    />
                  )}
                </FormField>
                {templates.length > 0 && (
                  <FormField label={t('attendance.shifts.editor.quickFill')}>
                    {(aria) => (
                      <div className="flex gap-2">
                        <select
                          {...aria}
                          value={quickTemplate}
                          onChange={(e) => setQuickTemplate(e.target.value)}
                          className="form-input min-h-11 sm:min-h-9 flex-1 min-w-0"
                        >
                          <option value="">{t('attendance.shifts.editor.pickTemplate')}</option>
                          {templates.map((tpl) => (
                            <option key={tpl.id} value={tpl.id}>
                              {tpl.name} ·{' '}
                              {tpl.is_open
                                ? t('attendance.shifts.modeOpen')
                                : timeRange(tpl.start_time, tpl.end_time)}
                            </option>
                          ))}
                        </select>
                        <button
                          type="button"
                          onClick={applyQuickFill}
                          disabled={!quickTemplate || selectedDays.length === 0}
                          className="btn-secondary shrink-0 min-h-11 sm:min-h-9"
                        >
                          {t('attendance.shifts.editor.apply')}
                        </button>
                      </div>
                    )}
                  </FormField>
                )}
              </div>

              {quickTemplate && (
                <fieldset className="space-y-2">
                  <legend className="text-sm font-medium">
                    {t('attendance.shifts.editor.selectDays')}
                  </legend>
                  <button
                    type="button"
                    className="btn-secondary min-h-11"
                    onClick={() => setSelectedDays([1, 2, 3, 4, 5])}
                  >
                    {t('attendance.shifts.editor.weekdays')}
                  </button>
                  <div className="flex flex-wrap gap-x-4">
                    {WEEK_ORDER.map((dow) => (
                      <label key={dow} className="inline-flex items-center gap-2 min-h-11 text-sm">
                        <input
                          type="checkbox"
                          checked={selectedDays.includes(dow)}
                          onChange={(event) =>
                            setSelectedDays(
                              event.target.checked
                                ? [...selectedDays, dow]
                                : selectedDays.filter((day) => day !== dow),
                            )
                          }
                        />
                        {weekdayName(dow, 'long')}
                      </label>
                    ))}
                  </div>
                </fieldset>
              )}

              <button
                type="button"
                className="btn-secondary min-h-11"
                onClick={() =>
                  setDayEdits(
                    Object.fromEntries(
                      draft.days.map((day) => [
                        day.day_of_week,
                        { ...day, mode: 'open', shift_template_id: '' },
                      ]),
                    ),
                  )
                }
              >
                {t('attendance.shifts.openAllWeek')}
              </button>

              {detail.company_default && (
                <p className="text-xs text-gray-500 dark:text-slate-400">
                  {t('attendance.shifts.editor.defaultIs', {
                    range: timeRange(
                      detail.company_default.start_time,
                      detail.company_default.end_time,
                    ),
                  })}
                </p>
              )}

              <ul className="divide-y divide-gray-100 dark:divide-slate-800 rounded-lg border border-gray-200 dark:border-slate-700">
                {WEEK_ORDER.map((dow) => {
                  const day = draft.days[dow];
                  const overnight =
                    day.mode === 'work' && isOvernight(day.start_time, day.end_time);
                  return (
                    <li key={dow} className="p-3 space-y-2">
                      <div className="flex items-center justify-between gap-3">
                        <span className="font-medium text-gray-900 dark:text-slate-100 w-24 shrink-0">
                          {weekdayName(dow, 'long')}
                        </span>
                        <select
                          value={day.mode}
                          onChange={(e) =>
                            updateDay(dow, {
                              mode: e.target.value as ShiftDayMode,
                              shift_template_id: '',
                            })
                          }
                          aria-label={t('attendance.shifts.editor.modeFor', {
                            day: weekdayName(dow, 'long'),
                          })}
                          className="form-input !w-auto min-h-11 sm:min-h-9 !py-1.5 sm:text-sm"
                        >
                          <option value="work">{modeLabel('work')}</option>
                          <option value="off">{modeLabel('off')}</option>
                          <option value="open">{modeLabel('open')}</option>
                          <option value="default">{modeLabel('default')}</option>
                        </select>
                      </div>
                      {(day.mode === 'work' || day.mode === 'open') && (
                        <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                          {templates.length > 0 && (
                            <select
                              value={day.shift_template_id}
                              onChange={(e) => applyTemplate(dow, e.target.value)}
                              aria-label={t('attendance.shifts.editor.templateFor', {
                                day: weekdayName(dow, 'long'),
                              })}
                              className="form-input col-span-2 sm:col-span-1 min-h-11 sm:min-h-9 !py-1.5 sm:text-sm"
                            >
                              <option value="">
                                {day.mode === 'work'
                                  ? t('attendance.shifts.editor.custom')
                                  : modeLabel('open')}
                              </option>
                              {templates.map((tpl) => (
                                <option key={tpl.id} value={tpl.id}>
                                  {tpl.name}
                                </option>
                              ))}
                            </select>
                          )}
                          {day.mode === 'work' && (
                            <>
                              <label className="flex flex-col gap-1 text-xs text-gray-500 dark:text-slate-400">
                                {t('attendance.shifts.editor.start')}
                                <input
                                  type="time"
                                  required
                                  value={day.start_time}
                                  onChange={(e) =>
                                    updateDay(dow, {
                                      start_time: e.target.value,
                                      shift_template_id: '',
                                    })
                                  }
                                  className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-9 !py-1.5 sm:text-sm"
                                />
                              </label>
                              <label className="flex flex-col gap-1 text-xs text-gray-500 dark:text-slate-400">
                                {t('attendance.shifts.editor.end')}
                                <input
                                  type="time"
                                  required
                                  value={day.end_time}
                                  onChange={(e) =>
                                    updateDay(dow, {
                                      end_time: e.target.value,
                                      shift_template_id: '',
                                    })
                                  }
                                  className="form-input w-full min-w-0 max-w-full min-h-11 sm:min-h-9 !py-1.5 sm:text-sm"
                                />
                              </label>
                              <label className="flex flex-col gap-1 text-xs text-gray-500 dark:text-slate-400 col-span-2 sm:col-span-1">
                                {t('attendance.shifts.editor.grace')}
                                <input
                                  type="number"
                                  inputMode="numeric"
                                  min={0}
                                  max={120}
                                  value={day.grace_minutes}
                                  onChange={(e) =>
                                    updateDay(dow, {
                                      grace_minutes: Math.max(
                                        0,
                                        Math.min(120, parseInt(e.target.value, 10) || 0),
                                      ),
                                      shift_template_id: '',
                                    })
                                  }
                                  className="form-input min-h-11 sm:min-h-9 !py-1.5 sm:text-sm"
                                />
                              </label>
                            </>
                          )}
                        </div>
                      )}
                      {overnight && (
                        <p className="text-xs text-indigo-700 dark:text-indigo-300 flex items-center gap-1.5">
                          <Moon className="w-3.5 h-3.5" aria-hidden="true" />
                          {t('attendance.shifts.editor.overnightHint')}
                        </p>
                      )}
                    </li>
                  );
                })}
              </ul>
            </form>
          )}
          {saveMut.isError && (
            <p role="alert" className="text-sm text-red-700 dark:text-red-300">
              {getErrorMessage(saveMut.error, t('attendance.shifts.editor.saveFailed'))}
            </p>
          )}
          <details className="space-y-2">
            <summary className="text-sm font-semibold cursor-pointer">
              {t('attendance.shifts.editor.history')}
            </summary>
            {detail.versions.length === 0 ? (
              <p className="text-sm text-gray-500 dark:text-slate-400">
                {t('attendance.shifts.editor.historyEmpty')}
              </p>
            ) : (
              <ul className="space-y-2">
                {detail.versions.map((v) => {
                  const status = versionStatus(v.effective_from);
                  return (
                    <li
                      key={v.effective_from}
                      className="rounded-lg border border-gray-200 dark:border-slate-700 p-3"
                    >
                      <div className="flex items-center justify-between gap-2 mb-1.5">
                        <span className="text-sm font-medium text-gray-900 dark:text-slate-100">
                          {v.effective_from === LEGACY_EFFECTIVE_FROM
                            ? t('attendance.shifts.editor.fromStart')
                            : t('attendance.shifts.editor.from', {
                                date: formatDateMedium(v.effective_from),
                              })}
                          <span className="ml-2 text-xs font-normal text-gray-500 dark:text-slate-400">
                            {t(`attendance.shifts.editor.status.${status}`)}
                          </span>
                        </span>
                        {status === 'upcoming' && !readOnly && !reviewDraft && (
                          <button
                            type="button"
                            onClick={() => void handleRemove(v.effective_from)}
                            disabled={busy}
                            className="btn-secondary !py-1 !px-2 text-xs min-h-11 sm:min-h-9"
                          >
                            <X className="w-3.5 h-3.5" aria-hidden="true" />
                            {t('attendance.shifts.editor.remove')}
                          </button>
                        )}
                      </div>
                      <ul className="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-0.5 text-xs text-gray-600 dark:text-slate-300">
                        {WEEK_ORDER.map((dow) => {
                          const d = v.days[dow];
                          return (
                            <li key={dow} className="flex gap-2">
                              <span className="w-10 shrink-0 text-gray-500 dark:text-slate-400">
                                {weekdayName(dow, 'short')}
                              </span>
                              <span>
                                {d.mode === 'work'
                                  ? `${d.template_name ? `${d.template_name} · ` : ''}${timeRange(d.start_time, d.end_time)}`
                                  : d.template_name || modeLabel(d.mode)}
                              </span>
                            </li>
                          );
                        })}
                      </ul>
                    </li>
                  );
                })}
              </ul>
            )}
          </details>
        </div>
      )}
    </Modal>
  );
}

function ShiftChangeReview({
  detail,
  draft,
  readOnly,
  templates,
  focusHeading,
}: {
  detail: EmployeeShiftDetail;
  draft: { effectiveFrom: string; days: DayDraft[] };
  readOnly: boolean;
  templates: ShiftTemplate[];
  focusHeading: (heading: HTMLHeadingElement | null) => void;
}) {
  const { t } = useTranslation();
  const { timeRange, modeLabel } = useShiftLabels();
  const existing = versionOn(detail, draft.effectiveFrom);
  const previous = draftFromVersion(existing);
  const next = detail.versions.filter((item) => item.effective_from > draft.effectiveFrom).at(-1);
  const templatesByDay = new Map(existing?.days.map((day) => [day.day_of_week, day.template_name]));
  const describe = (day: DayDraft, name?: string | null) => {
    const timing =
      day.mode === 'work' ? day : day.mode === 'default' ? detail.company_default : null;
    return (
      <>
        <span className="block">{name || modeLabel(day.mode)}</span>
        {timing && (
          <span className="block text-sm">{timeRange(timing.start_time, timing.end_time)}</span>
        )}
        {timing && (
          <span className="block text-xs text-gray-500 dark:text-slate-400">
            {t('attendance.shifts.graceShort', { minutes: timing.grace_minutes })}
          </span>
        )}
      </>
    );
  };
  return (
    <div className="space-y-3">
      {!readOnly && (
        <>
          <h3 className="font-semibold" tabIndex={-1} ref={focusHeading}>
            {t('attendance.shifts.editor.review')}
          </h3>
          <p className="text-sm">
            {t('attendance.shifts.editor.repeats', { date: formatDateMedium(draft.effectiveFrom) })}
          </p>
          {existing?.effective_from === draft.effectiveFrom && (
            <p className="text-sm">{t('attendance.shifts.editor.replaces')}</p>
          )}
          {next && (
            <p className="text-sm">
              {t('attendance.shifts.editor.until', { date: formatDateMedium(next.effective_from) })}
            </p>
          )}
        </>
      )}
      <div className="overflow-x-auto">
        <table className="w-full text-start text-sm">
          <thead>
            <tr className="text-start">
              <th className="p-2 text-start" scope="col">
                {t('attendance.shifts.day')}
              </th>
              <th className="p-2 text-start" scope="col">
                {t('attendance.shifts.editor.existing')}
              </th>
              {!readOnly && (
                <th className="p-2 text-start" scope="col">
                  {t('attendance.shifts.editor.proposed')}
                </th>
              )}
            </tr>
          </thead>
          <tbody className="divide-y divide-gray-200 dark:divide-slate-700">
            {WEEK_ORDER.map((dow) => {
              const proposed = draft.days[dow];
              const template =
                proposed.mode === 'work' || proposed.mode === 'open'
                  ? templates.find((item) => item.id === proposed.shift_template_id)
                  : undefined;
              return (
                <tr key={dow}>
                  <th className="p-2 text-start align-top" scope="row">
                    {weekdayName(dow, 'short')}
                  </th>
                  <td className="p-2 align-top">
                    {describe(previous[dow], templatesByDay.get(dow))}
                  </td>
                  {!readOnly && (
                    <td className="p-2 align-top">{describe(proposed, template?.name)}</td>
                  )}
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}

// ─── Tab ──────────────────────────────────────────────────────────────────────

function StaffShiftRow({ row, onEdit }: { row: EmployeeShiftOverview; onEdit: () => void }) {
  const { t } = useTranslation();
  const { timeRange, modeLabel } = useShiftLabels();
  const range = row.off_once
    ? t('attendance.shifts.cell.thisDate')
    : row.mode === 'off'
      ? ''
      : timeRange(row.start_time, row.end_time);
  return (
    <li className="flex items-center gap-3 p-3 sm:px-5">
      <div className="min-w-0 flex-1">
        <p className="font-medium text-gray-900 dark:text-slate-100 truncate">{row.full_name}</p>
        <p className="text-xs text-gray-500 dark:text-slate-400 truncate">
          {row.employee_number}
          {row.department ? ` · ${row.department}` : ''}
        </p>
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-xs">
          <span
            className={`inline-flex items-center rounded-full px-2 py-0.5 font-medium ${row.off_once ? OFF_ONCE_BADGE : MODE_BADGE[row.mode]}`}
          >
            {row.template_name || modeLabel(row.mode)}
          </span>
          {range && (
            <span className="text-gray-700 dark:text-slate-300 whitespace-nowrap">{range}</span>
          )}
          {row.mode !== 'off' && row.grace_minutes != null && (
            <span className="text-gray-500 dark:text-slate-400 whitespace-nowrap">
              {t('attendance.shifts.graceShort', { minutes: row.grace_minutes })}
            </span>
          )}
          {row.mode === 'default' && !row.start_time && (
            <span className="text-gray-500 dark:text-slate-400">
              {t('attendance.shifts.noSchedule')}
            </span>
          )}
          {row.next_effective_from && (
            <span className="inline-flex items-center gap-1 text-amber-700 dark:text-amber-300 whitespace-nowrap">
              <CalendarClock className="w-3.5 h-3.5" aria-hidden="true" />
              {t('attendance.shifts.changesFrom', {
                date: formatDateMedium(row.next_effective_from),
              })}
            </span>
          )}
        </div>
      </div>
      <button
        type="button"
        onClick={onEdit}
        aria-label={t('attendance.shifts.editNamed', { name: row.full_name })}
        className="btn-secondary shrink-0 min-h-11 sm:min-h-9 !py-1.5 !px-3 text-sm"
      >
        <Pencil className="w-4 h-4" aria-hidden="true" />
        <span className="hidden sm:inline">{t('attendance.shifts.edit')}</span>
      </button>
    </li>
  );
}

type OpenShift = (employee: EmployeeShiftOverview, date: string) => void;

function formatScheduledHours(minutes: number): string {
  const hours = minutes / 60;
  return Number.isInteger(hours) ? `${hours}h` : `${hours.toFixed(1)}h`;
}

function warningLabel(w: ShiftComplianceWarning, t: ReturnType<typeof useTranslation>['t']): string {
  switch (w.code) {
    case 'weekly_hours_exceeded':
      return t('attendance.shifts.warnings.weeklyHours', {
        hours: ((w.details?.scheduled_minutes ?? 0) / 60).toFixed(1).replace(/\.0$/, ''),
      });
    case 'no_weekly_rest_day':
      return t('attendance.shifts.warnings.noRestDay');
    case 'short_turnaround':
      return t('attendance.shifts.warnings.shortTurnaround', {
        hours: ((w.details?.rest_minutes ?? 0) / 60).toFixed(1).replace(/\.0$/, ''),
      });
    case 'monthly_ot_limit_exceeded':
      return t('attendance.shifts.warnings.monthlyOtExceeded', {
        hours: ((w.details?.monthly_ot_minutes ?? 0) / 60).toFixed(1).replace(/\.0$/, ''),
      });
    case 'monthly_ot_limit_near':
      return t('attendance.shifts.warnings.monthlyOtNear', {
        hours: ((w.details?.monthly_ot_minutes ?? 0) / 60).toFixed(1).replace(/\.0$/, ''),
      });
    default:
      return w.code;
  }
}

function WeeklyRoster({
  dates,
  employees,
  dailyCoverage,
  open,
}: {
  dates: string[];
  employees: WeekRosterEmployee[];
  dailyCoverage: DailyCoverageSummary[];
  open: OpenShift;
}) {
  const { t } = useTranslation();
  const { timeRange, modeLabel } = useShiftLabels();
  return (
    <div className="overflow-x-auto">
      <table className="w-full min-w-[60rem] text-sm">
        <caption className="sr-only">{t('attendance.shifts.week')}</caption>
        <thead className="text-gray-600 dark:text-slate-300">
          <tr>
            <th scope="col" className="sticky start-0 bg-[var(--card)] p-3 text-start">
              {t('attendance.shifts.employee')}
            </th>
            {dates.map((date, index) => {
              const cov = dailyCoverage[index];
              const dow = WEEK_ORDER[index] ?? new Date(`${date}T00:00:00Z`).getUTCDay();
              return (
                <th key={date} scope="col" className="p-2 text-start">
                  <div className="flex items-center gap-1.5">
                    <span>{weekdayName(dow, 'short')}</span>
                    {cov?.is_holiday && (
                      <span
                        title={cov.holiday_name ?? t('attendance.shifts.holiday')}
                        className="rounded bg-amber-100 dark:bg-amber-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-amber-800 dark:text-amber-200"
                      >
                        PH
                      </span>
                    )}
                  </div>
                  <span className="block font-normal">{formatDateDayMonth(date)}</span>
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
          {employees.map((employee) => (
            <tr key={employee.employee_id}>
              <th scope="row" className="sticky start-0 bg-[var(--card)] p-3 text-start align-top">
                <div className="font-medium text-gray-900 dark:text-slate-100">
                  {employee.full_name}
                </div>
                <span className="block text-xs font-normal text-gray-500 dark:text-slate-400">
                  {employee.department || employee.employee_number} ·{' '}
                  <span className="tabular-nums font-medium">
                    {formatScheduledHours(employee.weekly_scheduled_minutes)}
                  </span>
                </span>
                {employee.warnings.length > 0 && (
                  <div className="mt-1 flex flex-wrap gap-1">
                    {employee.warnings.map((w, idx) => (
                      <span
                        key={`${w.code}-${idx}`}
                        className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                          w.severity === 'critical'
                            ? 'bg-red-100 text-red-800 dark:bg-red-500/20 dark:text-red-200'
                            : 'bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-200'
                        }`}
                      >
                        <AlertTriangle className="w-2.5 h-2.5 shrink-0" aria-hidden="true" />
                        {warningLabel(w, t)}
                      </span>
                    ))}
                  </div>
                )}
              </th>
              {dates.map((date) => {
                const cell = employee.days.find((d) => d.date === date);
                if (!cell) {
                  return (
                    <td key={date} className="p-2">
                      {t('attendance.shifts.unavailable')}
                    </td>
                  );
                }
                const label = cell.template_name || modeLabel(cell.mode);
                const timing = cell.off_once
                  ? t('attendance.shifts.cell.thisDate')
                  : timeRange(cell.start_time, cell.end_time);
                const overviewRow: EmployeeShiftOverview = {
                  employee_id: employee.employee_id,
                  full_name: employee.full_name,
                  employee_number: employee.employee_number,
                  department: employee.department,
                  mode: cell.mode,
                  start_time: cell.start_time,
                  end_time: cell.end_time,
                  grace_minutes: cell.grace_minutes,
                  template_name: cell.template_name,
                  has_own_schedule: employee.has_own_schedule,
                  current_effective_from: employee.current_effective_from,
                  next_effective_from: employee.next_effective_from,
                  off_once: cell.off_once,
                };
                return (
                  <td key={date} className="p-1 align-top">
                    <button
                      type="button"
                      aria-label={[employee.full_name, formatDateWeekday(date), label, timing]
                        .filter(Boolean)
                        .join(', ')}
                      className={`w-full min-h-11 rounded-md px-2 py-1 text-start text-xs focus-visible:ring-2 ${
                        cell.on_leave
                          ? 'bg-sky-50 text-sky-900 border border-sky-200 dark:bg-sky-500/15 dark:text-sky-200 dark:border-sky-500/30'
                          : cell.off_once
                            ? OFF_ONCE_BADGE
                            : MODE_BADGE[cell.mode]
                      }`}
                      onClick={() => open(overviewRow, date)}
                    >
                      <span className="flex items-center justify-between gap-1 font-medium">
                        <span className="truncate">{label}</span>
                        {cell.has_date_override && !cell.off_once && (
                          <span className="shrink-0 rounded bg-black/10 dark:bg-white/15 px-1 text-[9px] uppercase">
                            {t('attendance.shifts.overrideBadge')}
                          </span>
                        )}
                      </span>
                      {timing && <span className="block tabular-nums">{timing}</span>}
                      {cell.mode === 'default' && !timing && (
                        <span>{t('attendance.shifts.noSchedule')}</span>
                      )}
                      {(cell.on_leave || cell.leave_status === 'pending') && cell.leave_type_name && (
                        <span className="block text-[10px] font-medium mt-0.5">
                          {cell.leave_type_name}
                          {cell.leave_status === 'pending' ? ` (${t('enums.requestStatus.pending')})` : ''}
                        </span>
                      )}
                    </button>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
        {dailyCoverage.length > 0 && (
          <tfoot className="border-t-2 border-gray-200 dark:border-slate-700 bg-gray-50/70 dark:bg-slate-900/50 text-xs">
            <tr>
              <th scope="row" className="sticky start-0 bg-gray-50 dark:bg-slate-900 p-3 text-start font-semibold text-gray-700 dark:text-slate-200">
                {t('attendance.shifts.coverageTitle')}
              </th>
              {dailyCoverage.map((cov) => (
                <td key={cov.date} className="p-2 align-top text-gray-600 dark:text-slate-300 space-y-0.5 tabular-nums">
                  <div className="font-semibold text-gray-900 dark:text-slate-100">
                    {t('attendance.shifts.coverageScheduled', { count: cov.scheduled_count })}
                  </div>
                  {(cov.off_count > 0 || cov.leave_count > 0) && (
                    <div className="text-[11px] text-gray-500 dark:text-slate-400">
                      {cov.off_count > 0 ? t('attendance.shifts.coverageOff', { count: cov.off_count }) : ''}
                      {cov.off_count > 0 && cov.leave_count > 0 ? ' · ' : ''}
                      {cov.leave_count > 0 ? t('attendance.shifts.coverageLeave', { count: cov.leave_count }) : ''}
                    </div>
                  )}
                  {cov.by_template.slice(0, 3).map((item) => (
                    <div key={`${item.template_id ?? 'default'}-${item.template_name}`} className="text-[11px] truncate">
                      {item.template_name}: {item.count}
                    </div>
                  ))}
                </td>
              ))}
            </tr>
          </tfoot>
        )}
      </table>
    </div>
  );
}

export function ShiftsTab() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const desktop = useMediaQuery('(min-width: 768px)');
  const [weekSelected, setWeekSelected] = useState(true);
  const weekly = desktop && weekSelected;
  const [date, setDate] = useState('');
  const [search, setSearch] = useState('');
  const [department, setDepartment] = useState('');
  const [bulkOpen, setBulkOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [editing, setEditing] = useState<{ id: string; name: string; date: string } | null>(null);
  const [cell, setCell] = useState<{
    id: string;
    name: string;
    date: string;
    mode: ShiftDayMode;
    offOnce: boolean;
  } | null>(null);

  const requestedWeekStart = date ? mondayOf(date) : undefined;
  const weekRosterQuery = useQuery({
    queryKey: ['shift-week-roster', requestedWeekStart ?? ''],
    queryFn: () => getWeekRoster(requestedWeekStart),
    enabled: weekly,
  });

  const agendaOverviewQuery = useQuery({
    queryKey: ['shift-overview', date],
    queryFn: () => getShiftOverview(date || undefined),
    enabled: !weekly,
  });

  const templatesQuery = useQuery({ queryKey: ['shift-templates'], queryFn: listShiftTemplates });
  const templates = templatesQuery.data ?? [];

  const [serverToday, setServerToday] = useState('');
  const discoveredToday =
    weekRosterQuery.data?.today || (!date ? agendaOverviewQuery.data?.date : '') || '';
  useEffect(() => {
    if (discoveredToday && discoveredToday !== serverToday) {
      setServerToday(discoveredToday);
    }
  }, [discoveredToday, serverToday]);
  const today = discoveredToday || serverToday;
  const selectedDate = date || today;
  const start = weekly ? (weekRosterQuery.data?.start_date ?? (selectedDate ? mondayOf(selectedDate) : '')) : selectedDate;
  const weekDates =
    weekly && start
      ? Array.from({ length: 7 }, (_, i) => addDays(start, i))
      : start
        ? [start]
        : [];

  const copyWeekMut = useMutation({
    mutationFn: ({ sourceStart, targetStart }: { sourceStart: string; targetStart: string }) =>
      copyPreviousWeek({ source_start_date: sourceStart, target_start_date: targetStart }),
    onSuccess: (res) => {
      toast.success(
        t('attendance.shifts.copyWeekSuccess', {
          employees: res.updated_employees,
          days: res.updated_days,
        }),
      );
      void queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      void queryClient.invalidateQueries({ queryKey: ['employee-shifts'] });
    },
    onError: (e) => toast.error(getErrorMessage(e, t('attendance.shifts.copyWeekFailed'))),
  });

  const staffOverview: EmployeeShiftOverview[] = weekly
    ? (weekRosterQuery.data?.employees ?? []).map((emp) => {
        const firstDay = emp.days[0];
        return {
          employee_id: emp.employee_id,
          full_name: emp.full_name,
          employee_number: emp.employee_number,
          department: emp.department,
          mode: firstDay?.mode ?? 'default',
          start_time: firstDay?.start_time ?? null,
          end_time: firstDay?.end_time ?? null,
          grace_minutes: firstDay?.grace_minutes ?? null,
          template_name: firstDay?.template_name ?? null,
          has_own_schedule: emp.has_own_schedule,
          current_effective_from: emp.current_effective_from,
          next_effective_from: emp.next_effective_from,
          off_once: firstDay?.off_once ?? false,
        };
      })
    : (agendaOverviewQuery.data?.employees ?? []);

  const departments = [
    ...new Set(staffOverview.flatMap((row) => (row.department ? [row.department] : []))),
  ].sort((a, b) => a.localeCompare(b));
  const q = search.trim().toLowerCase();

  const filteredWeekEmployees = (weekRosterQuery.data?.employees ?? []).filter(
    (row) =>
      (!department || row.department === department) &&
      [row.full_name, row.employee_number, row.department].some((value) =>
        value?.toLowerCase().includes(q),
      ),
  );

  const rows = staffOverview
    .filter(
      (row) =>
        (!department || row.department === department) &&
        [row.full_name, row.employee_number, row.department].some((value) =>
          value?.toLowerCase().includes(q),
        ),
    )
    .sort((a, b) => {
      const timing = weekly ? 0 : (a.start_time ?? '99').localeCompare(b.start_time ?? '99');
      return timing || a.full_name.localeCompare(b.full_name);
    });

  const activeQuery = weekly ? weekRosterQuery : agendaOverviewQuery;
  const failed = activeQuery.isError ? activeQuery : undefined;
  const loading = activeQuery.isLoading;
  const canOpenBulk = staffOverview.length > 0 && Boolean(today);

  const open: OpenShift = (row, viewedDate) => {
    const target = {
      id: row.employee_id,
      name: row.full_name,
      date: viewedDate,
      mode: row.mode,
      offOnce: row.off_once,
    };
    if (today && viewedDate < today) setEditing(target);
    else setCell(target);
  };

  return (
    <div className="space-y-6">
      <div className="card !p-0 overflow-hidden">
        <div className="p-4 sm:p-5 border-b border-gray-100 dark:border-slate-800 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="font-semibold text-gray-900 dark:text-slate-100">
              {t('attendance.shifts.title')}
            </h2>
            <button
              type="button"
              className="btn-primary min-h-11"
              disabled={!canOpenBulk}
              onClick={() => setBulkOpen(true)}
            >
              {t('attendance.shifts.bulk.title')}
            </button>
            <div className="flex flex-wrap items-center gap-2">
              {weekly && start && today && addDays(start, 6) >= today && (
                <button
                  type="button"
                  disabled={copyWeekMut.isPending}
                  onClick={async () => {
                    const sourceStart = addDays(start, -7);
                    const ok = await confirmDialog({
                      description: t('attendance.shifts.copyWeekConfirm', {
                        source: formatDateMedium(sourceStart),
                        target: formatDateMedium(start),
                      }),
                      confirmLabel: t('attendance.shifts.copyWeek'),
                    });
                    if (ok) {
                      copyWeekMut.mutate({ sourceStart, targetStart: start });
                    }
                  }}
                  className="btn-secondary min-h-11"
                >
                  {copyWeekMut.isPending ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Copy className="w-4 h-4" aria-hidden="true" />
                  )}
                  {t('attendance.shifts.copyWeek')}
                </button>
              )}
              <button
                type="button"
                className="btn-secondary min-h-11"
                disabled={!today}
                onClick={() => setImportOpen(true)}
              >
                {t('attendance.shifts.rosterImport.title')}
              </button>
              <HelpArticleLink slug="import-roster" compact />
            </div>
            {desktop && (
              <div className="flex gap-2">
                <button
                  type="button"
                  aria-pressed={weekly}
                  onClick={() => setWeekSelected(true)}
                  className={weekly ? 'btn-primary' : 'btn-secondary'}
                >
                  {t('attendance.shifts.week')}
                </button>
                <button
                  type="button"
                  aria-pressed={!weekly}
                  onClick={() => setWeekSelected(false)}
                  className={weekly ? 'btn-secondary' : 'btn-primary'}
                >
                  {t('attendance.shifts.agenda')}
                </button>
              </div>
            )}
          </div>
          <div className="grid grid-cols-3 sm:flex sm:flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={!start}
              onClick={() => setDate(addDays(start, weekly ? -7 : -1))}
              className="btn-secondary min-h-11 text-xs sm:text-sm px-2 sm:px-4"
            >
              {t(weekly ? 'attendance.shifts.previousWeek' : 'attendance.shifts.previousDay')}
            </button>
            <button
              type="button"
              disabled={!today}
              onClick={() => setDate('')}
              className="btn-secondary min-h-11 text-xs sm:text-sm px-2 sm:px-4 sm:order-3"
            >
              {t('attendance.shifts.today')}
            </button>
            <button
              type="button"
              disabled={!start}
              onClick={() => setDate(addDays(start, weekly ? 7 : 1))}
              className="btn-secondary min-h-11 text-xs sm:text-sm px-2 sm:px-4 sm:order-2"
            >
              {t(weekly ? 'attendance.shifts.nextWeek' : 'attendance.shifts.nextAgendaDay')}
            </button>
            <label className="col-span-3 sm:col-auto sm:order-4 flex items-center gap-2 text-sm">
              <span className="shrink-0">{t('attendance.shifts.date')}</span>
              <input
                type="date"
                value={selectedDate}
                min={FIRST_ROSTER_DATE}
                max={LAST_ROSTER_DATE}
                onChange={(e) => {
                  if (!e.target.value || validRosterDate(e.target.value)) setDate(e.target.value);
                }}
                className="form-input min-h-11 w-full min-w-0 max-w-full sm:!w-auto"
              />
            </label>
          </div>
          <div className="flex flex-wrap gap-2">
            <label className="relative flex-1 min-w-0 w-full sm:w-auto sm:min-w-40">
              <span className="sr-only">{t('attendance.shifts.search')}</span>
              <Search
                className="w-4 h-4 absolute start-3 top-1/2 -translate-y-1/2 text-gray-400"
                aria-hidden="true"
              />
              <input
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t('attendance.shifts.search')}
                className="form-input !ps-9 min-h-11"
              />
            </label>
            <select
              aria-label={t('attendance.shifts.department')}
              value={department}
              onChange={(e) => setDepartment(e.target.value)}
              className="form-input w-full sm:!w-auto min-h-11"
            >
              <option value="">{t('attendance.shifts.allDepartments')}</option>
              {department && !departments.includes(department) && (
                <option value={department}>{department}</option>
              )}
              {departments.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          </div>
          {start && (
            <h3 className="text-sm font-medium" aria-live="polite">
              {weekly
                ? `${formatDateMedium(start)} – ${formatDateMedium(weekDates.at(-1) ?? start)}`
                : formatDateWeekday(start)}
            </h3>
          )}
        </div>
        {loading ? (
          <div className="flex justify-center py-10" role="status" aria-label={t('common.loading')}>
            <div className="spinner" />
          </div>
        ) : failed ? (
          <div className="flex flex-col items-center gap-3 py-8 text-center" role="alert">
            <AlertCircle className="w-8 h-8 text-red-500" aria-hidden="true" />
            <p className="text-sm">
              {getErrorMessage(failed.error, t('attendance.shifts.loadFailed'))}
            </p>
            <button
              type="button"
              onClick={() => void activeQuery.refetch()}
              className="btn-secondary"
            >
              <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
              {t('common.retry')}
            </button>
          </div>
        ) : (weekly ? filteredWeekEmployees.length === 0 : rows.length === 0) ? (
          <p className="p-5 text-sm text-gray-500 dark:text-slate-400">
            {q || department ? t('attendance.shifts.noMatch') : t('attendance.shifts.empty')}
          </p>
        ) : weekly ? (
          <WeeklyRoster
            dates={weekDates}
            employees={filteredWeekEmployees}
            dailyCoverage={weekRosterQuery.data?.daily_coverage ?? []}
            open={open}
          />
        ) : (
          <ul className="divide-y divide-gray-100 dark:divide-slate-800">
            {rows.map((row) => (
              <StaffShiftRow
                key={row.employee_id}
                row={row}
                onEdit={() => open(row, agendaOverviewQuery.data?.date ?? selectedDate)}
              />
            ))}
          </ul>
        )}
      </div>

      <TemplatesCard
        templates={templates}
        isLoading={templatesQuery.isLoading}
        isError={templatesQuery.isError}
        retry={() => void templatesQuery.refetch()}
      />

      <ShiftSwapsPanel />

      {bulkOpen && today && (
        <BulkShiftModal
          staff={staffOverview}
          templates={templates}
          today={today}
          date={selectedDate}
          onClose={() => setBulkOpen(false)}
          onPublished={setDate}
        />
      )}
      {importOpen && today && (
        <RosterImportModal
          today={today}
          date={selectedDate}
          onClose={() => setImportOpen(false)}
          onPublished={setDate}
        />
      )}
      {cell && (
        <ShiftCellMenu
          employeeId={cell.id}
          employeeName={cell.name}
          date={cell.date}
          mode={cell.mode}
          offOnce={cell.offOnce}
          staff={rows}
          templates={templates}
          onClose={() => setCell(null)}
          onEditWeek={() => {
            setEditing(cell);
            setCell(null);
          }}
        />
      )}
      {editing && (
        <ShiftEditorModal
          employeeId={editing.id}
          employeeName={editing.name}
          viewedDate={editing.date}
          templates={templates}
          onClose={() => setEditing(null)}
        />
      )}
    </div>
  );
}
