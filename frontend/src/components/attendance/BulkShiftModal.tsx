import { useEffect, useRef, useState } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Modal } from '@/components/ui/Modal';
import {
  hhmm, isOvernight, previewBulkShift, publishBulkShift,
  type BulkShiftPreview, type BulkShiftRequest, type EmployeeShiftOverview, type ShiftDay, type ShiftTemplate,
} from '@/api/shifts';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatDateMedium, weekdayName } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';

const WEEKDAYS = [1, 2, 3, 4, 5, 6, 0];
const STAFF_LIMIT = 200;
type Decision = 'exclude' | 'replace';

export function BulkShiftModal({ staff, templates, today, date, onClose, onPublished }: {
  staff: EmployeeShiftOverview[];
  templates: ShiftTemplate[];
  today: string;
  date: string;
  onClose: () => void;
  onPublished: (date: string) => void;
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const desktop = useMediaQuery('(min-width: 768px)');
  const heading = useRef<HTMLHeadingElement>(null);
  const [stage, setStage] = useState<'staff' | 'pattern' | 'review' | 'published'>('staff');
  const [filter, setFilter] = useState('');
  const [selected, setSelected] = useState<string[]>([]);
  const [templateId, setTemplateId] = useState('');
  const [effectiveFrom, setEffectiveFrom] = useState(date >= today ? date : today);
  const [weekdays, setWeekdays] = useState([1, 2, 3, 4, 5]);
  const [review, setReview] = useState<{ batch: BulkShiftRequest; preview: BulkShiftPreview }>();
  const [decisions, setDecisions] = useState<Record<string, Decision | ''>>({});
  const [published, setPublished] = useState(0);

  useEffect(() => { heading.current?.focus(); }, [stage]);

  const previewMutation = useMutation({
    mutationFn: async (batch: BulkShiftRequest) => ({ batch, preview: await previewBulkShift(batch) }),
    onSuccess: (result) => {
      setReview(result);
      setDecisions({});
      setStage('review');
    },
  });
  const publishMutation = useMutation({
    mutationFn: (snapshot: NonNullable<typeof review>) => publishBulkShift({
      batch: snapshot.batch,
      token: snapshot.preview.token,
      replace_ids: Object.keys(decisions).filter((id) => decisions[id] === 'replace'),
      exclude_ids: Object.keys(decisions).filter((id) => decisions[id] === 'exclude'),
    }),
    onSuccess: (result, snapshot) => {
      void queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      void queryClient.invalidateQueries({ queryKey: ['employee-shifts'] });
      onPublished(snapshot.batch.effective_from);
      setPublished(result.published);
      setStage('published');
    },
  });

  const busy = previewMutation.isPending || publishMutation.isPending;
  const employees = review?.preview.employees ?? [];
  const conflicts = employees.filter((employee) => employee.replaces_existing && employee.changes.length > 0);
  const remaining = employees.filter((employee) => employee.changes.length && decisions[employee.employee_id] !== 'exclude').length;
  const unresolved = conflicts.some((employee) => !decisions[employee.employee_id]);
  const search = filter.trim().toLocaleLowerCase();
  const visible = staff.filter((person) => [person.full_name, person.employee_number, person.department]
    .some((value) => value?.toLocaleLowerCase().includes(search)));

  function describe(day: ShiftDay) {
    if (day.mode === 'open') return day.template_name || t('attendance.shifts.modeOpen');
    if (day.mode === 'off') return t('attendance.shifts.modeOff');
    const timing = day.mode === 'default' ? review?.preview.company_default : day;
    const label = day.mode === 'default' ? t('attendance.shifts.modeDefault') : day.template_name ?? t('attendance.shifts.modeWork');
    if (!timing?.start_time || !timing.end_time) return label;
    const range = `${hhmm(timing.start_time)}–${hhmm(timing.end_time)}`;
    const overnight = isOvernight(timing.start_time, timing.end_time) ? ` (${t('attendance.shifts.nextDay')})` : '';
    return `${label} · ${range}${overnight} · ${t('attendance.shifts.graceShort', { minutes: timing.grace_minutes })}`;
  }

  function requestPreview() {
    publishMutation.reset();
    previewMutation.mutate({ employee_ids: selected, template_id: templateId, effective_from: effectiveFrom, weekdays });
  }

  return (
    <Modal open onClose={() => { if (!busy) onClose(); }} title={t('attendance.shifts.bulk.title')} maxWidth="max-w-3xl">
      <div className="space-y-4">
        <h3 ref={heading} tabIndex={-1} className="text-base font-semibold">{t(`attendance.shifts.bulk.${stage}`)}</h3>
        {stage === 'staff' && (
          <>
            <label className="block">
              {t('attendance.shifts.search')}
              <input type="search" value={filter} onChange={(event) => setFilter(event.target.value)} className="form-input mt-1" />
            </label>
            <ul className="divide-y divide-[var(--border)]">
              {visible.map((person) => {
                const checked = selected.includes(person.employee_id);
                return (
                  <li key={person.employee_id}>
                    <label className="flex min-h-11 items-center gap-3 py-2 cursor-pointer">
                      <input type="checkbox" checked={checked} disabled={!checked && selected.length >= STAFF_LIMIT}
                        onChange={() => setSelected(checked ? selected.filter((id) => id !== person.employee_id) : [...selected, person.employee_id])} />
                      <span className="text-[var(--foreground)]">{person.full_name}<small className="block text-[var(--muted-foreground)]">{person.employee_number}{person.department ? ` · ${person.department}` : ''}</small></span>
                    </label>
                  </li>
                );
              })}
            </ul>
            {visible.length === 0 && <p>{t('attendance.shifts.noMatch')}</p>}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span aria-live="polite">{t('attendance.shifts.bulk.selected', { count: selected.length })}</span>
              <button type="button" className="btn-primary min-h-11" disabled={!selected.length} onClick={() => setStage('pattern')}>{t('attendance.shifts.bulk.pattern')}</button>
            </div>
          </>
        )}
        {stage === 'pattern' && (
          <form className="space-y-4" onSubmit={(event) => { event.preventDefault(); if (weekdays.length && !busy) requestPreview(); }}>
            <label className="block">
              {t('attendance.shifts.bulk.template')}
              <select className="form-input mt-1" required value={templateId} onChange={(event) => setTemplateId(event.target.value)}>
                <option value="">{t('attendance.shifts.editor.pickTemplate')}</option>
                {templates.map((template) => <option key={template.id} value={template.id}>{template.name} · {template.is_open ? t('attendance.shifts.modeOpen') : `${hhmm(template.start_time)}–${hhmm(template.end_time)}`}</option>)}
              </select>
            </label>
            {!templates.length && <p>{t('attendance.shifts.bulk.noTemplates')}</p>}
            <label className="block">
              {t('attendance.shifts.editor.effectiveFrom')}
              <input className="form-input mt-1 w-full min-w-0 max-w-full" type="date" min={today} required value={effectiveFrom} onChange={(event) => setEffectiveFrom(event.target.value)} />
            </label>
            <fieldset>
              <legend>{t('attendance.shifts.bulk.days')}</legend>
              <div className="flex flex-wrap gap-x-4">
                {WEEKDAYS.map((day) => <label key={day} className="flex min-h-11 items-center gap-2">
                  <input type="checkbox" checked={weekdays.includes(day)} onChange={() => setWeekdays(weekdays.includes(day) ? weekdays.filter((item) => item !== day) : [...weekdays, day])} />
                  {weekdayName(day, 'short')}
                </label>)}
              </div>
            </fieldset>
            {previewMutation.isError && <p role="alert" className="text-red-700 dark:text-red-300">{getErrorMessage(previewMutation.error, t('attendance.shifts.loadFailed'))}</p>}
            <div className="flex flex-wrap justify-between gap-2">
              <button type="button" className="btn-secondary min-h-11 flex-1 sm:flex-none" disabled={busy} onClick={() => setStage('staff')}>{t('common.back')}</button>
              <button type="submit" className="btn-primary min-h-11 flex-1 sm:flex-none" disabled={busy || !weekdays.length || !templateId}>{t('attendance.shifts.bulk.review')}</button>
            </div>
          </form>
        )}
        {stage === 'review' && review && (
          <>
            <p>{t('attendance.shifts.editor.repeats', { date: formatDateMedium(review.batch.effective_from) })}</p>
            <div className="divide-y divide-[var(--border)]">
              {employees.map((employee) => {
                const id = employee.employee_id;
                const decision = decisions[id];
                const person = staff.find((item) => item.employee_id === id);
                const changedDays = (
                  <ul className="space-y-2">
                    {WEEKDAYS.flatMap((day) => employee.changes.filter(({ after }) => after.day_of_week === day)).map(({ before, after }) => (
                      <li key={after.day_of_week} className="grid gap-1 text-sm sm:grid-cols-[5rem_1fr_1fr]">
                        <span className="font-medium text-[var(--foreground)]">{weekdayName(after.day_of_week, 'short')}</span>
                        <span><small className="block text-[var(--muted-foreground)]">{t('attendance.shifts.editor.existing')}</small>{describe(before)}</span>
                        <span><small className="block text-[var(--muted-foreground)]">{t('attendance.shifts.editor.proposed')}</small>{describe(after)}</span>
                      </li>
                    ))}
                  </ul>
                );
                return (
                  <section key={id} className="space-y-3 py-3">
                    <h4 className="font-medium text-[var(--foreground)]">{person?.full_name} <small className="text-[var(--muted-foreground)]">{person?.employee_number}</small></h4>
                    {!employee.changes.length && <p>{t('attendance.shifts.bulk.noChanges')}</p>}
                    {employee.replaces_existing && employee.changes.length > 0 && (
                      <label className="block rounded-md bg-amber-50 p-3 text-amber-950 dark:bg-amber-950 dark:text-amber-100">
                        {t('attendance.shifts.bulk.conflict')}
                        <select className="form-input mt-1" value={decision ?? ''} disabled={busy} onChange={(event) => setDecisions({ ...decisions, [id]: event.target.value as Decision | '' })}>
                          <option value="">{t('attendance.shifts.bulk.decide')}</option>
                          <option value="exclude">{t('attendance.shifts.bulk.exclude')}</option>
                          <option value="replace">{t('attendance.shifts.bulk.replace')}</option>
                        </select>
                      </label>
                    )}
                    {decision !== 'exclude' && employee.changes.length > 0 && (desktop ? changedDays : (
                      <details>
                        <summary className="min-h-11 py-2">{t('attendance.shifts.bulk.changedDays', { count: employee.changes.length })}</summary>
                        {changedDays}
                      </details>
                    ))}
                    {employee.next_effective_from && decision !== 'exclude' && employee.changes.length > 0 &&
                      <p className="text-sm">{t('attendance.shifts.editor.until', { date: formatDateMedium(employee.next_effective_from) })}</p>}
                  </section>
                );
              })}
            </div>
            {publishMutation.isError && <p role="alert" className="text-red-700 dark:text-red-300">{getErrorMessage(publishMutation.error, t('attendance.shifts.editor.saveFailed'))}</p>}
            {previewMutation.isError && <p role="alert">{getErrorMessage(previewMutation.error, t('attendance.shifts.loadFailed'))}</p>}
            <div className="flex flex-wrap justify-between gap-2">
              <button type="button" className="btn-secondary min-h-11 flex-1 sm:flex-none" disabled={busy} onClick={() => setStage('pattern')}>{t('common.back')}</button>
              {publishMutation.isError && <button type="button" className="btn-secondary min-h-11 flex-1 sm:flex-none" disabled={busy} onClick={requestPreview}>{t('attendance.shifts.bulk.refresh')}</button>}
              <button type="button" className="btn-primary min-h-11 flex-1 sm:flex-none" disabled={busy || unresolved || !remaining || publishMutation.isError || previewMutation.isError} onClick={() => publishMutation.mutate(review)}>
                {t('attendance.shifts.bulk.publish', { count: remaining })}
              </button>
            </div>
          </>
        )}
        {stage === 'published' && (
          <>
            <p role="status">{t('attendance.shifts.bulk.result', { count: published })}</p>
            <button type="button" className="btn-primary min-h-11" onClick={onClose}>{t('common.done')}</button>
          </>
        )}
      </div>
    </Modal>
  );
}
