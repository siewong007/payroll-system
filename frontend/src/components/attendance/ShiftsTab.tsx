import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient, keepPreviousData } from '@tanstack/react-query';
import { AlertCircle, CalendarClock, Loader2, Moon, Pencil, Plus, RefreshCw, Search, Trash2, X } from 'lucide-react';
import {
  createShiftTemplate,
  deleteEmployeeShiftVersion,
  deleteShiftTemplate,
  getEmployeeShifts,
  getShiftOverview,
  hhmm,
  isOvernight,
  listShiftTemplates,
  saveEmployeeShifts,
  updateShiftTemplate,
  type EmployeeShiftDetail,
  type EmployeeShiftOverview,
  type ShiftDayMode,
  type ShiftTemplate,
} from '@/api/shifts';
import { Modal } from '@/components/ui/Modal';
import { FormField } from '@/components/ui/FormField';
import { useToast } from '@/lib/toast';
import { useConfirm } from '@/lib/confirm';
import { formatDateMedium, weekdayName } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';

/** Monday-first display order; values are JS day-of-week (0 = Sunday). */
const WEEK_ORDER = [1, 2, 3, 4, 5, 6, 0];

/** Rows saved before shift versioning carry this effective date (migration 1046). */
const LEGACY_EFFECTIVE_FROM = '1970-01-01';

const MODE_BADGE: Record<ShiftDayMode, string> = {
  work: 'bg-indigo-50 text-indigo-800 border border-indigo-200 dark:bg-indigo-500/12 dark:text-indigo-300 dark:border-indigo-500/25',
  off: 'bg-gray-100 text-gray-700 border border-gray-200 dark:bg-slate-800 dark:text-slate-300 dark:border-slate-700',
  default: 'bg-emerald-50 text-emerald-800 border border-emerald-200 dark:bg-emerald-500/12 dark:text-emerald-300 dark:border-emerald-500/25',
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
        : t('attendance.shifts.modeDefault');
  return { timeRange, modeLabel };
}

// ─── Templates ────────────────────────────────────────────────────────────────

interface TemplateDraft {
  id?: string;
  name: string;
  start_time: string;
  end_time: string;
  grace_minutes: number;
}

const EMPTY_TEMPLATE: TemplateDraft = { name: '', start_time: '09:00', end_time: '18:00', grace_minutes: 15 };

function TemplatesCard({ templates, isLoading }: { templates: ShiftTemplate[]; isLoading: boolean }) {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const { timeRange } = useShiftLabels();
  const [draft, setDraft] = useState<TemplateDraft | null>(null);

  const saveMut = useMutation({
    mutationFn: (d: TemplateDraft) => {
      const body = { name: d.name, start_time: d.start_time, end_time: d.end_time, grace_minutes: d.grace_minutes };
      return d.id ? updateShiftTemplate(d.id, body) : createShiftTemplate(body);
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['shift-templates'] });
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
          <h2 className="font-semibold text-gray-900 dark:text-slate-100">{t('attendance.shifts.templates.title')}</h2>
          <p className="text-sm text-gray-500 dark:text-slate-400">{t('attendance.shifts.templates.body')}</p>
        </div>
        {!draft && (
          <button type="button" onClick={() => setDraft({ ...EMPTY_TEMPLATE })} className="btn-secondary shrink-0 min-h-11 sm:min-h-9 !py-1.5">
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
              <FormField label={t('attendance.shifts.editor.start')}>
                {(aria) => (
                  <input {...aria} type="time" required value={draft.start_time} onChange={(e) => setDraft({ ...draft, start_time: e.target.value })} className="form-input" />
                )}
              </FormField>
              <FormField label={t('attendance.shifts.editor.end')}>
                {(aria) => (
                  <input {...aria} type="time" required value={draft.end_time} onChange={(e) => setDraft({ ...draft, end_time: e.target.value })} className="form-input" />
                )}
              </FormField>
              <FormField label={t('attendance.shifts.editor.grace')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    min={0}
                    max={120}
                    value={draft.grace_minutes}
                    onChange={(e) => setDraft({ ...draft, grace_minutes: Math.max(0, Math.min(120, parseInt(e.target.value, 10) || 0)) })}
                    className="form-input"
                  />
                )}
              </FormField>
            </div>
            {isOvernight(draft.start_time, draft.end_time) && (
              <p className="text-xs text-indigo-700 dark:text-indigo-300 flex items-center gap-1.5">
                <Moon className="w-3.5 h-3.5" aria-hidden="true" />
                {t('attendance.shifts.editor.overnightHint')}
              </p>
            )}
            <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
              <button type="button" onClick={() => setDraft(null)} disabled={saveMut.isPending} className="btn-secondary">
                {t('common.cancel')}
              </button>
              <button type="submit" disabled={saveMut.isPending} className="btn-primary">
                {saveMut.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
                {saveMut.isPending ? t('common.saving') : t('common.save')}
              </button>
            </div>
          </form>
        )}

        {isLoading ? (
          <div className="flex justify-center py-4"><div className="spinner" /></div>
        ) : templates.length === 0 ? (
          !draft && <p className="text-sm text-gray-500 dark:text-slate-400">{t('attendance.shifts.templates.empty')}</p>
        ) : (
          <ul className="flex flex-wrap gap-2">
            {templates.map((tpl) => (
              <li key={tpl.id} className="flex items-center gap-1 rounded-full border border-gray-200 dark:border-slate-700 pl-3 pr-1 py-1 text-sm">
                <span className="font-medium text-gray-900 dark:text-slate-100">{tpl.name}</span>
                <span className="text-gray-500 dark:text-slate-400 whitespace-nowrap">{timeRange(tpl.start_time, tpl.end_time)}</span>
                <button
                  type="button"
                  onClick={() => setDraft({ id: tpl.id, name: tpl.name, start_time: hhmm(tpl.start_time), end_time: hhmm(tpl.end_time), grace_minutes: tpl.grace_minutes })}
                  aria-label={t('attendance.shifts.templates.editNamed', { name: tpl.name })}
                  className="p-2 rounded-full hover:bg-gray-100 dark:hover:bg-slate-800 text-gray-500"
                >
                  <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  onClick={() => void handleDelete(tpl)}
                  aria-label={t('attendance.shifts.templates.deleteNamed', { name: tpl.name })}
                  className="p-2 rounded-full hover:bg-red-50 dark:hover:bg-red-500/10 text-red-600"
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

function draftFromDetail(detail: EmployeeShiftDetail): DayDraft[] {
  // Start from the newest saved week (an upcoming one if there is one), so a
  // follow-up tweak does not lose it; otherwise all days on the company default.
  const base = detail.versions[0];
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
  templates,
  onClose,
}: {
  employeeId: string;
  employeeName: string;
  templates: ShiftTemplate[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const { timeRange, modeLabel } = useShiftLabels();

  const { data: detail, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['employee-shifts', employeeId],
    queryFn: () => getEmployeeShifts(employeeId),
  });

  const detailKey = detail ? `${detail.employee_id}:${detail.versions.map((v) => v.effective_from + v.saved_at).join('|')}` : '';
  const [draftState, setDraftState] = useState<{ key: string; effectiveFrom: string; days: DayDraft[] } | null>(null);
  const draft =
    draftState && draftState.key === detailKey
      ? draftState
      : detail
        ? {
            key: detailKey,
            // Prefilled from an upcoming change? Default to its date so saving edits it.
            effectiveFrom:
              detail.versions[0] && detail.versions[0].effective_from > detail.today
                ? detail.versions[0].effective_from
                : detail.today,
            days: draftFromDetail(detail),
          }
        : null;
  const [quickTemplate, setQuickTemplate] = useState('');

  const updateDay = (dow: number, patch: Partial<DayDraft>) => {
    if (!draft) return;
    setDraftState({ ...draft, days: draft.days.map((d) => (d.day_of_week === dow ? { ...d, ...patch } : d)) });
  };

  const applyTemplate = (dow: number, templateId: string) => {
    const tpl = templates.find((x) => x.id === templateId);
    if (!tpl) {
      updateDay(dow, { shift_template_id: '' });
      return;
    }
    updateDay(dow, {
      mode: 'work',
      shift_template_id: tpl.id,
      start_time: hhmm(tpl.start_time),
      end_time: hhmm(tpl.end_time),
      grace_minutes: tpl.grace_minutes,
    });
  };

  const applyQuickFill = () => {
    const tpl = templates.find((x) => x.id === quickTemplate);
    if (!draft || !tpl) return;
    setDraftState({
      ...draft,
      days: draft.days.map((d) =>
        d.mode === 'off'
          ? d
          : {
              ...d,
              mode: 'work',
              shift_template_id: tpl.id,
              start_time: hhmm(tpl.start_time),
              end_time: hhmm(tpl.end_time),
              grace_minutes: tpl.grace_minutes,
            },
      ),
    });
  };

  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: ['employee-shifts', employeeId] });
    void queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
  };

  const saveMut = useMutation({
    mutationFn: () => {
      if (!draft) throw new Error('no draft');
      return saveEmployeeShifts(employeeId, {
        effective_from: draft.effectiveFrom,
        days: draft.days.map((d) =>
          d.mode === 'work'
            ? {
                day_of_week: d.day_of_week,
                mode: d.mode,
                start_time: d.start_time,
                end_time: d.end_time,
                grace_minutes: d.grace_minutes,
                shift_template_id: d.shift_template_id || null,
              }
            : { day_of_week: d.day_of_week, mode: d.mode },
        ),
      });
    },
    onSuccess: () => {
      invalidate();
      toast.success(t('attendance.shifts.editor.saved'));
      onClose();
    },
    onError: (e) => toast.error(getErrorMessage(e, t('attendance.shifts.editor.saveFailed'))),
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
        if (!busy) onClose();
      }}
      title={t('attendance.shifts.editor.title', { name: employeeName })}
      maxWidth="max-w-3xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
          <button type="button" onClick={onClose} disabled={busy} className="btn-secondary">
            {t('common.cancel')}
          </button>
          <button type="button" onClick={() => saveMut.mutate()} disabled={busy || !draft} className="btn-primary inline-flex items-center justify-center gap-2">
            {saveMut.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
            {saveMut.isPending ? t('common.saving') : t('attendance.shifts.editor.save')}
          </button>
        </div>
      }
    >
      {isLoading ? (
        <div className="flex justify-center py-10"><div className="spinner" /></div>
      ) : isError || !detail || !draft ? (
        <div className="flex flex-col items-center gap-3 py-8 text-center">
          <AlertCircle className="w-8 h-8 text-red-500" aria-hidden="true" />
          <p className="text-sm text-gray-600 dark:text-slate-300">{getErrorMessage(error, t('attendance.shifts.editor.loadFailed'))}</p>
          <button type="button" onClick={() => void refetch()} className="btn-secondary !py-1.5">
            <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
            {t('common.retry')}
          </button>
        </div>
      ) : (
        <div className="space-y-5">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label={t('attendance.shifts.editor.effectiveFrom')} hint={t('attendance.shifts.editor.effectiveHint')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  required
                  min={detail.today}
                  value={draft.effectiveFrom}
                  onChange={(e) => setDraftState({ ...draft, effectiveFrom: e.target.value })}
                  className="form-input min-h-11 sm:min-h-9"
                />
              )}
            </FormField>
            {templates.length > 0 && (
              <FormField label={t('attendance.shifts.editor.quickFill')} hint={t('attendance.shifts.editor.quickFillHint')}>
                {(aria) => (
                  <div className="flex gap-2">
                    <select {...aria} value={quickTemplate} onChange={(e) => setQuickTemplate(e.target.value)} className="form-input min-h-11 sm:min-h-9 flex-1 min-w-0">
                      <option value="">{t('attendance.shifts.editor.pickTemplate')}</option>
                      {templates.map((tpl) => (
                        <option key={tpl.id} value={tpl.id}>
                          {tpl.name} · {timeRange(tpl.start_time, tpl.end_time)}
                        </option>
                      ))}
                    </select>
                    <button type="button" onClick={applyQuickFill} disabled={!quickTemplate} className="btn-secondary shrink-0 min-h-11 sm:min-h-9">
                      {t('attendance.shifts.editor.apply')}
                    </button>
                  </div>
                )}
              </FormField>
            )}
          </div>

          {detail.company_default && (
            <p className="text-xs text-gray-500 dark:text-slate-400">
              {t('attendance.shifts.editor.defaultIs', {
                range: timeRange(detail.company_default.start_time, detail.company_default.end_time),
              })}
            </p>
          )}

          <ul className="divide-y divide-gray-100 dark:divide-slate-800 rounded-lg border border-gray-200 dark:border-slate-700">
            {WEEK_ORDER.map((dow) => {
              const day = draft.days[dow];
              const overnight = day.mode === 'work' && isOvernight(day.start_time, day.end_time);
              return (
                <li key={dow} className="p-3 space-y-2">
                  <div className="flex items-center justify-between gap-3">
                    <span className="font-medium text-gray-900 dark:text-slate-100 w-24 shrink-0">{weekdayName(dow, 'long')}</span>
                    <select
                      value={day.mode}
                      onChange={(e) => updateDay(dow, { mode: e.target.value as ShiftDayMode })}
                      aria-label={t('attendance.shifts.editor.modeFor', { day: weekdayName(dow, 'long') })}
                      className="form-input !w-auto min-h-11 sm:min-h-9 !py-1.5 text-sm"
                    >
                      <option value="work">{modeLabel('work')}</option>
                      <option value="off">{modeLabel('off')}</option>
                      <option value="default">{modeLabel('default')}</option>
                    </select>
                  </div>
                  {day.mode === 'work' && (
                    <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                      {templates.length > 0 && (
                        <select
                          value={day.shift_template_id}
                          onChange={(e) => applyTemplate(dow, e.target.value)}
                          aria-label={t('attendance.shifts.editor.templateFor', { day: weekdayName(dow, 'long') })}
                          className="form-input col-span-2 sm:col-span-1 min-h-11 sm:min-h-9 !py-1.5 text-sm"
                        >
                          <option value="">{t('attendance.shifts.editor.custom')}</option>
                          {templates.map((tpl) => (
                            <option key={tpl.id} value={tpl.id}>{tpl.name}</option>
                          ))}
                        </select>
                      )}
                      <label className="flex flex-col gap-1 text-xs text-gray-500 dark:text-slate-400">
                        {t('attendance.shifts.editor.start')}
                        <input
                          type="time"
                          required
                          value={day.start_time}
                          onChange={(e) => updateDay(dow, { start_time: e.target.value, shift_template_id: '' })}
                          className="form-input min-h-11 sm:min-h-9 !py-1.5 text-sm"
                        />
                      </label>
                      <label className="flex flex-col gap-1 text-xs text-gray-500 dark:text-slate-400">
                        {t('attendance.shifts.editor.end')}
                        <input
                          type="time"
                          required
                          value={day.end_time}
                          onChange={(e) => updateDay(dow, { end_time: e.target.value, shift_template_id: '' })}
                          className="form-input min-h-11 sm:min-h-9 !py-1.5 text-sm"
                        />
                      </label>
                      <label className="flex flex-col gap-1 text-xs text-gray-500 dark:text-slate-400">
                        {t('attendance.shifts.editor.grace')}
                        <input
                          type="number"
                          min={0}
                          max={120}
                          value={day.grace_minutes}
                          onChange={(e) =>
                            updateDay(dow, {
                              grace_minutes: Math.max(0, Math.min(120, parseInt(e.target.value, 10) || 0)),
                              shift_template_id: '',
                            })
                          }
                          className="form-input min-h-11 sm:min-h-9 !py-1.5 text-sm"
                        />
                      </label>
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

          <section className="space-y-2">
            <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100">{t('attendance.shifts.editor.history')}</h3>
            {detail.versions.length === 0 ? (
              <p className="text-sm text-gray-500 dark:text-slate-400">{t('attendance.shifts.editor.historyEmpty')}</p>
            ) : (
              <ul className="space-y-2">
                {detail.versions.map((v) => {
                  const status = versionStatus(v.effective_from);
                  return (
                    <li key={v.effective_from} className="rounded-lg border border-gray-200 dark:border-slate-700 p-3">
                      <div className="flex items-center justify-between gap-2 mb-1.5">
                        <span className="text-sm font-medium text-gray-900 dark:text-slate-100">
                          {v.effective_from === LEGACY_EFFECTIVE_FROM
                            ? t('attendance.shifts.editor.fromStart')
                            : t('attendance.shifts.editor.from', { date: formatDateMedium(v.effective_from) })}
                          <span className="ml-2 text-xs font-normal text-gray-500 dark:text-slate-400">
                            {t(`attendance.shifts.editor.status.${status}`)}
                          </span>
                        </span>
                        {status === 'upcoming' && (
                          <button
                            type="button"
                            onClick={() => void handleRemove(v.effective_from)}
                            disabled={busy}
                            className="btn-secondary !py-1 !px-2 text-xs min-h-9"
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
                              <span className="w-10 shrink-0 text-gray-500 dark:text-slate-400">{weekdayName(dow, 'short')}</span>
                              <span>
                                {d.mode === 'work'
                                  ? `${d.template_name ? `${d.template_name} · ` : ''}${timeRange(d.start_time, d.end_time)}`
                                  : modeLabel(d.mode)}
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
          </section>
        </div>
      )}
    </Modal>
  );
}

// ─── Tab ──────────────────────────────────────────────────────────────────────

function StaffShiftRow({ row, onEdit }: { row: EmployeeShiftOverview; onEdit: () => void }) {
  const { t } = useTranslation();
  const { timeRange, modeLabel } = useShiftLabels();
  const range = row.mode === 'off' ? '' : timeRange(row.start_time, row.end_time);
  return (
    <li className="flex items-center gap-3 p-3 sm:px-5">
      <div className="min-w-0 flex-1">
        <p className="font-medium text-gray-900 dark:text-slate-100 truncate">{row.full_name}</p>
        <p className="text-xs text-gray-500 dark:text-slate-400 truncate">
          {row.employee_number}
          {row.department ? ` · ${row.department}` : ''}
        </p>
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-xs">
          <span className={`inline-flex items-center rounded-full px-2 py-0.5 font-medium ${MODE_BADGE[row.mode]}`}>
            {row.mode === 'work' && row.template_name ? row.template_name : modeLabel(row.mode)}
          </span>
          {range && <span className="text-gray-700 dark:text-slate-300 whitespace-nowrap">{range}</span>}
          {row.mode !== 'off' && row.grace_minutes != null && (
            <span className="text-gray-500 dark:text-slate-400 whitespace-nowrap">
              {t('attendance.shifts.graceShort', { minutes: row.grace_minutes })}
            </span>
          )}
          {row.mode === 'default' && !row.start_time && (
            <span className="text-gray-500 dark:text-slate-400">{t('attendance.shifts.noSchedule')}</span>
          )}
          {row.next_effective_from && (
            <span className="inline-flex items-center gap-1 text-amber-700 dark:text-amber-300 whitespace-nowrap">
              <CalendarClock className="w-3.5 h-3.5" aria-hidden="true" />
              {t('attendance.shifts.changesFrom', { date: formatDateMedium(row.next_effective_from) })}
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

export function ShiftsTab() {
  const { t } = useTranslation();
  const [date, setDate] = useState('');
  const [search, setSearch] = useState('');
  const [editing, setEditing] = useState<{ id: string; name: string } | null>(null);

  const overview = useQuery({
    queryKey: ['shift-overview', date],
    queryFn: () => getShiftOverview(date || undefined),
    placeholderData: keepPreviousData,
  });
  const templatesQuery = useQuery({ queryKey: ['shift-templates'], queryFn: listShiftTemplates });
  const templates = useMemo(() => templatesQuery.data ?? [], [templatesQuery.data]);

  const rows = useMemo(() => {
    const all = overview.data?.employees ?? [];
    const q = search.trim().toLowerCase();
    if (!q) return all;
    return all.filter(
      (r) =>
        r.full_name.toLowerCase().includes(q) ||
        r.employee_number.toLowerCase().includes(q) ||
        (r.department ?? '').toLowerCase().includes(q),
    );
  }, [overview.data, search]);

  return (
    <div className="space-y-6">
      <div className="card !p-0 overflow-hidden">
        <div className="p-4 sm:p-5 border-b border-gray-100 dark:border-slate-800 space-y-3">
          <div>
            <h2 className="font-semibold text-gray-900 dark:text-slate-100">{t('attendance.shifts.title')}</h2>
            <p className="text-sm text-gray-500 dark:text-slate-400">{t('attendance.shifts.body')}</p>
          </div>
          <div className="flex flex-col sm:flex-row gap-2">
            <label className="relative flex-1">
              <span className="sr-only">{t('attendance.shifts.search')}</span>
              <Search className="w-4 h-4 absolute left-3 top-1/2 -translate-y-1/2 text-gray-400" aria-hidden="true" />
              <input
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t('attendance.shifts.search')}
                className="form-input !pl-9 min-h-11 sm:min-h-9"
              />
            </label>
            <label className="flex items-center gap-2 text-sm text-gray-600 dark:text-slate-300">
              <span className="whitespace-nowrap">{t('attendance.shifts.date')}</span>
              <input
                type="date"
                value={date || overview.data?.date || ''}
                onChange={(e) => setDate(e.target.value)}
                className="form-input min-h-11 sm:min-h-9 !w-auto"
              />
            </label>
          </div>
        </div>

        {overview.isLoading ? (
          <div className="flex justify-center py-10"><div className="spinner" /></div>
        ) : overview.isError ? (
          <div className="flex flex-col items-center gap-3 py-8 text-center">
            <AlertCircle className="w-8 h-8 text-red-500" aria-hidden="true" />
            <p className="text-sm text-gray-600 dark:text-slate-300">{getErrorMessage(overview.error, t('attendance.shifts.loadFailed'))}</p>
            <button type="button" onClick={() => void overview.refetch()} className="btn-secondary !py-1.5">
              <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
              {t('common.retry')}
            </button>
          </div>
        ) : rows.length === 0 ? (
          <p className="p-5 text-sm text-gray-500 dark:text-slate-400">
            {search ? t('attendance.shifts.noMatch') : t('attendance.shifts.empty')}
          </p>
        ) : (
          <ul className="divide-y divide-gray-100 dark:divide-slate-800">
            {rows.map((row) => (
              <StaffShiftRow key={row.employee_id} row={row} onEdit={() => setEditing({ id: row.employee_id, name: row.full_name })} />
            ))}
          </ul>
        )}
      </div>

      <TemplatesCard templates={templates} isLoading={templatesQuery.isLoading} />

      {editing && (
        <ShiftEditorModal
          employeeId={editing.id}
          employeeName={editing.name}
          templates={templates}
          onClose={() => setEditing(null)}
        />
      )}
    </div>
  );
}
