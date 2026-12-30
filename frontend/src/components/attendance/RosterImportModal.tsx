import { useEffect, useRef, useState } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  downloadRosterTemplate,
  hhmm,
  isOvernight,
  previewRosterImport,
  publishRosterImport,
  type RosterImportPreview,
  type RosterImportScope,
  type RosterNameChoice,
  type ShiftDay,
} from '@/api/shifts';
import { addDays, mondayOf } from './shiftDraft';
import { Modal } from '@/components/ui/Modal';
import { triggerBlobDownload } from '@/lib/download';
import { formatDateMedium, weekdayName } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';

const week = [1, 2, 3, 4, 5, 6, 0];

function choiceList(choices: Record<string, string>): RosterNameChoice[] | undefined {
  const list = Object.entries(choices)
    .filter(([, employeeId]) => employeeId)
    .map(([name, employee_id]): RosterNameChoice => ({ name, employee_id }));
  return list.length ? list : undefined;
}
type Decision = '' | 'replace' | 'exclude';

export function RosterImportModal({
  today,
  date,
  onClose,
  onPublished,
}: {
  today: string;
  date: string;
  onClose: () => void;
  onPublished: (date: string) => void;
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const heading = useRef<HTMLHeadingElement>(null);
  const [stage, setStage] = useState<'upload' | 'review' | 'confirm' | 'published'>('upload');
  const [file, setFile] = useState<File>();
  const [fileError, setFileError] = useState('');
  const [effectiveFrom, setEffectiveFrom] = useState(date >= today ? date : today);
  const [scope, setScope] = useState<RosterImportScope>('week_only');
  const [review, setReview] = useState<RosterImportPreview>();
  const [decisions, setDecisions] = useState<Record<string, Decision>>({});
  const [nameChoices, setNameChoices] = useState<Record<string, string>>({});
  useEffect(() => {
    heading.current?.focus();
  }, [stage]);

  const download = useMutation({
    mutationFn: (weekOf: string) => downloadRosterTemplate(weekOf),
    onSuccess: (blob) => triggerBlobDownload(blob, 'weekly-roster.xlsx'),
  });
  const downloadDuty = useMutation({
    mutationFn: (weekOf: string) => downloadRosterTemplate(weekOf, 'duty_roster'),
    onSuccess: (blob) => triggerBlobDownload(blob, 'duty-roster.xlsx'),
  });
  const preview = useMutation({
    mutationFn: ({ workbook, choices }: { workbook: File; choices: Record<string, string> }) =>
      choiceList(choices)
        ? previewRosterImport(workbook, effectiveFrom, scope, choiceList(choices))
        : previewRosterImport(workbook, effectiveFrom, scope),
    onSuccess: (result) => {
      setReview(result);
      setDecisions({});
      setStage('review');
    },
  });
  const publish = useMutation({
    mutationFn: (snapshot: RosterImportPreview) =>
      publishRosterImport({
        batch: snapshot.batch,
        token: snapshot.preview.token,
        replace_ids: Object.keys(decisions).filter((id) => decisions[id] === 'replace'),
        exclude_ids: Object.keys(decisions).filter((id) => decisions[id] === 'exclude'),
      }),
    onSuccess: (_, snapshot) => {
      void queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      void queryClient.invalidateQueries({ queryKey: ['employee-shifts'] });
      void queryClient.invalidateQueries({ queryKey: ['shift-templates'] });
      onPublished(snapshot.batch.effective_from);
      setStage('published');
    },
  });

  const busy = preview.isPending || publish.isPending;
  const list = review?.preview.employees ?? [];
  const changed = list.filter((person) => person.changes.length);
  const included = changed.filter((person) => decisions[person.employee_id] !== 'exclude');
  const unresolved = changed.some(
    (person) => person.replaces_existing && !decisions[person.employee_id],
  );
  const names = new Map(review?.staff.map((person) => [person.employee_id, person]));
  const dateText = review ? formatDateMedium(review.batch.effective_from) : '';
  const settings = review?.setting_changes ?? [];
  const scopeText =
    review?.batch.scope === 'week_only'
      ? t('attendance.shifts.rosterImport.dateRange', {
          start: dateText,
          end: formatDateMedium(addDays(mondayOf(review.batch.effective_from), 6)),
        })
      : t('attendance.shifts.editor.repeats', { date: dateText });
  const changedDays = changed.reduce((total, person) => total + person.changes.length, 0);

  function dayHeading(day: number) {
    if (review?.batch.scope !== 'week_only') return weekdayName(day, 'short');
    const columnDate = addDays(mondayOf(review.batch.effective_from), (day + 6) % 7);
    return `${weekdayName(day, 'short')} · ${formatDateMedium(columnDate)}`;
  }

  function label(day: ShiftDay) {
    if (day.mode === 'open') return day.template_name || t('attendance.shifts.rosterImport.flexi');
    if (day.mode === 'off') return t('attendance.shifts.modeOff');
    if (day.mode === 'default') return t('attendance.shifts.modeDefault');
    const name = day.template_name ?? t('attendance.shifts.modeWork');
    const overnight = isOvernight(day.start_time, day.end_time)
      ? ` (${t('attendance.shifts.nextDay')})`
      : '';
    return `${name} · ${hhmm(day.start_time)}–${hhmm(day.end_time)}${overnight} · ${t('attendance.shifts.graceShort', { minutes: day.grace_minutes })}`;
  }

  function validate() {
    if (file && effectiveFrom) {
      publish.reset();
      setNameChoices({});
      preview.mutate({ workbook: file, choices: {} });
    }
  }

  return (
    <Modal
      open
      onClose={() => {
        if (!busy) onClose();
      }}
      title={t('attendance.shifts.rosterImport.title')}
      maxWidth="max-w-5xl"
    >
      <div className="space-y-4">
        <h3 ref={heading} tabIndex={-1} className="font-semibold">
          {t(`attendance.shifts.rosterImport.${stage}`)}
        </h3>
        {stage === 'upload' && (
          <form
            className="space-y-4"
            onSubmit={(event) => {
              event.preventDefault();
              validate();
            }}
          >
            <p className="text-sm">{t('attendance.shifts.rosterImport.instructions')}</p>
            <label className="block">
              {t(
                scope === 'week_only'
                  ? 'attendance.shifts.rosterImport.weekOf'
                  : 'attendance.shifts.editor.effectiveFrom',
              )}
              <input
                type="date"
                className="form-input mt-1 w-full min-w-0 max-w-full"
                min={today}
                required
                value={effectiveFrom}
                disabled={busy}
                onChange={(event) => setEffectiveFrom(event.target.value)}
              />
            </label>
            <fieldset disabled={busy}>
              <legend>{t('attendance.shifts.cell.applyTo')}</legend>
              {(['week_only', 'repeat_weekly'] as const).map((option) => (
                <label key={option} className="flex min-h-11 items-center gap-2">
                  <input
                    type="radio"
                    name="import-scope"
                    checked={scope === option}
                    onChange={() => setScope(option)}
                  />
                  {t(`attendance.shifts.rosterImport.${option}`)}
                </label>
              ))}
            </fieldset>
            <p className="text-sm">
              {t(
                scope === 'week_only'
                  ? 'attendance.shifts.rosterImport.weekHint'
                  : 'attendance.shifts.rosterImport.repeatHint',
              )}
            </p>
            <button
              type="button"
              className="btn-secondary min-h-11"
              disabled={download.isPending || !effectiveFrom || effectiveFrom < today}
              onClick={() => download.mutate(effectiveFrom)}
            >
              {t('attendance.shifts.rosterImport.template')}
            </button>
            <button
              type="button"
              className="btn-secondary min-h-11 sm:ms-2"
              disabled={downloadDuty.isPending || !effectiveFrom || effectiveFrom < today}
              onClick={() => downloadDuty.mutate(effectiveFrom)}
            >
              {t('attendance.shifts.rosterImport.dutyTemplate')}
            </button>
            {(download.isError || downloadDuty.isError) && (
              <p role="alert">{t('attendance.shifts.rosterImport.templateFailed')}</p>
            )}
            <label className="min-w-0">
              {t('attendance.shifts.rosterImport.file')}
              <input
                type="file"
                accept=".xlsx"
                className="form-input mt-1 min-w-0"
                disabled={busy}
                onChange={(event) => {
                  const picked = event.target.files?.[0];
                  preview.reset();
                  if (picked && picked.size > 4 * 1024 * 1024) {
                    setFile(undefined);
                    setFileError(t('serverErrors.fileTooLargeMaximumSizeIsXMb', { arg0: 4 }));
                    return;
                  }
                  setFileError('');
                  setFile(picked);
                }}
              />
            </label>
            {file && <p className="break-all text-sm">{file.name}</p>}
            {fileError && (
              <p role="alert" className="text-red-700 dark:text-red-300">
                {fileError}
              </p>
            )}
            {preview.isError && (
              <p role="alert" className="whitespace-pre-line text-red-700 dark:text-red-300">
                {getErrorMessage(preview.error, t('attendance.shifts.loadFailed'))}
              </p>
            )}
            <button
              className="btn-primary min-h-11"
              type="submit"
              disabled={!file || !effectiveFrom || busy}
            >
              {t(busy ? 'common.loading' : 'attendance.shifts.bulk.review')}
            </button>
          </form>
        )}
        {stage === 'review' && (
          <>
            <p>{scopeText}</p>
            {review?.duty_roster && (
              <section className="space-y-3 rounded-xl border border-[var(--border)] p-3">
                <p className="text-sm">
                  {t('attendance.shifts.rosterImport.dutyDetected', {
                    start: formatDateMedium(review.duty_roster.week_start),
                    end: formatDateMedium(review.duty_roster.week_end),
                  })}
                </p>
                {review.duty_roster.names.some((n) => n.status !== 'matched') && (
                  <div className="space-y-2">
                    <h4 className="font-medium">{t('attendance.shifts.rosterImport.dutyNames')}</h4>
                    {review.duty_roster.names
                      .filter((n) => n.status !== 'matched')
                      .map((n) => (
                        <label key={n.name} className="block text-sm">
                          <strong>{n.name}</strong>
                          {' · '}
                          {t(`attendance.shifts.rosterImport.dutyStatus.${n.status}`)}
                          <select
                            className="form-input mt-1 min-h-11"
                            value={nameChoices[n.name] ?? n.employee_id ?? ''}
                            disabled={busy}
                            onChange={(event) => {
                              const next = { ...nameChoices, [n.name]: event.target.value };
                              setNameChoices(next);
                              if (file) preview.mutate({ workbook: file, choices: next });
                            }}
                          >
                            <option value="">{t('attendance.shifts.rosterImport.dutyPick')}</option>
                            {(n.candidates.length
                              ? review.duty_roster!.staff.filter((p) =>
                                  n.candidates.includes(p.employee_id),
                                )
                              : review.duty_roster!.staff
                            ).map((p) => (
                              <option key={p.employee_id} value={p.employee_id}>
                                {p.full_name} ({p.employee_number})
                              </option>
                            ))}
                          </select>
                        </label>
                      ))}
                    <p className="text-sm">{t('attendance.shifts.rosterImport.dutyAliasHint')}</p>
                  </div>
                )}
                {review.duty_roster.skipped.length > 0 && (
                  <div>
                    <h4 className="font-medium">
                      {t('attendance.shifts.rosterImport.dutySkipped')}
                    </h4>
                    <ul className="list-disc space-y-1 ps-5 text-sm">
                      {review.duty_roster.skipped.map((item, index) => (
                        <li key={`${item.name}-${item.date ?? ''}-${index}`}>
                          {item.name} ·{' '}
                          {t(`attendance.shifts.rosterImport.dutySkipReason.${item.reason}`, {
                            defaultValue: item.reason,
                          })}
                          {item.date ? ` · ${formatDateMedium(item.date)}` : ''}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
                {review.duty_roster.notes.length > 0 && (
                  <details>
                    <summary className="min-h-11 py-2 font-medium">
                      {t('attendance.shifts.rosterImport.dutyNotes')}
                    </summary>
                    <ul className="list-disc space-y-1 ps-5 text-sm">
                      {review.duty_roster.notes.map((note, index) => (
                        <li key={`${note.name}-${note.date}-${index}`}>
                          {note.name} · {formatDateMedium(note.date)} · {note.text}
                        </li>
                      ))}
                    </ul>
                  </details>
                )}
              </section>
            )}
            {settings.length > 0 && (
              <section>
                <h4 className="font-medium">{t('attendance.shifts.rosterImport.settings')}</h4>
                <ul className="space-y-1">
                  {settings.map((setting) => (
                    <li key={setting.name}>
                      {t(
                        setting.created
                          ? 'attendance.shifts.rosterImport.createSetting'
                          : 'attendance.shifts.rosterImport.updateSetting',
                        { name: setting.name },
                      )}
                      {' · '}
                      {setting.mode === 'open'
                        ? t('attendance.shifts.rosterImport.flexi')
                        : `${hhmm(setting.start_time)}–${hhmm(setting.end_time)}${isOvernight(setting.start_time, setting.end_time) ? ` (${t('attendance.shifts.nextDay')})` : ''} · ${t('attendance.shifts.graceShort', { minutes: setting.grace_minutes })}`}
                    </li>
                  ))}
                </ul>
              </section>
            )}
            {changed.length ? (
              <p>
                {t('attendance.shifts.rosterImport.summary', {
                  employees: changed.length,
                  days: changedDays,
                })}
              </p>
            ) : (
              <p>{t('attendance.shifts.bulk.noChanges')}</p>
            )}
            {changed.length > 0 && (
              <div className="hidden overflow-x-auto md:block rounded-xl border border-[var(--border)]">
                <table className="data-table min-w-[44rem]">
                  <caption className="sr-only">
                    {t('attendance.shifts.rosterImport.review')}
                  </caption>
                  <thead>
                    <tr>
                      <th scope="col" className="text-start">
                        {t('attendance.shifts.employee')}
                      </th>
                      {week.map((day) => (
                        <th key={day} scope="col" className="text-start">
                          {dayHeading(day)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {changed.map((person) => (
                      <tr
                        key={person.employee_id}
                        className={
                          decisions[person.employee_id] === 'exclude'
                            ? 'align-top opacity-60'
                            : 'align-top'
                        }
                      >
                        <th scope="row" className="text-start font-medium">
                          {names.get(person.employee_id)?.full_name}
                          <small className="block font-normal text-[var(--muted-foreground)]">
                            {names.get(person.employee_id)?.employee_number}
                          </small>
                        </th>
                        {week.map((day) => {
                          const change = person.changes.find(
                            ({ after }) => after.day_of_week === day,
                          );
                          return (
                            <td key={day}>
                              {change ? (
                                <>
                                  <span className="block text-[var(--muted-foreground)]">
                                    {label(change.before)} →
                                  </span>
                                  <strong>{label(change.after)}</strong>
                                </>
                              ) : (
                                t('attendance.shifts.rosterImport.keep')
                              )}
                            </td>
                          );
                        })}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            <div className="divide-y divide-[var(--border)]">
              {changed.map((person) => {
                const name = names.get(person.employee_id)?.full_name;
                const groups = new Map<string, string[]>();
                week.forEach((day) => {
                  const change = person.changes.find(({ after }) => after.day_of_week === day);
                  if (!change) return;
                  const transition = `${label(change.before)} → ${label(change.after)}`;
                  groups.set(transition, [...(groups.get(transition) ?? []), dayHeading(day)]);
                });
                return (
                  <section key={person.employee_id} className="space-y-2 py-2">
                    <details className="md:hidden">
                      <summary className="min-h-11 py-2 font-medium">
                        {name} ·{' '}
                        {t('attendance.shifts.bulk.changedDays', { count: person.changes.length })}
                      </summary>
                      <ul className="space-y-2 ps-4 text-sm">
                        {Array.from(groups, ([transition, days]) => (
                          <li key={transition}>
                            <strong>{days.join(', ')}</strong> · {transition}
                          </li>
                        ))}
                      </ul>
                    </details>
                    {person.replaces_existing && (
                      <label className="block rounded-lg bg-amber-50 p-3 text-amber-950 dark:bg-amber-950 dark:text-amber-100">
                        {name} · {t('attendance.shifts.bulk.conflict')}
                        <select
                          className="form-input mt-1 min-h-11"
                          value={decisions[person.employee_id] ?? ''}
                          onChange={(event) =>
                            setDecisions({
                              ...decisions,
                              [person.employee_id]: event.target.value as Decision,
                            })
                          }
                        >
                          <option value="">{t('attendance.shifts.bulk.decide')}</option>
                          <option value="exclude">{t('attendance.shifts.bulk.exclude')}</option>
                          <option value="replace">{t('attendance.shifts.bulk.replace')}</option>
                        </select>
                      </label>
                    )}
                    {review?.batch.scope === 'repeat_weekly' &&
                      person.next_effective_from &&
                      decisions[person.employee_id] !== 'exclude' && (
                        <p className="text-sm">
                          {name} ·{' '}
                          {t('attendance.shifts.editor.until', {
                            date: formatDateMedium(person.next_effective_from),
                          })}
                        </p>
                      )}
                  </section>
                );
              })}
            </div>
            <div className="flex flex-wrap justify-between gap-2">
              <button
                type="button"
                className="btn-secondary min-h-11 flex-1 sm:flex-none"
                onClick={() => setStage('upload')}
              >
                {t('common.back')}
              </button>
              <button
                type="button"
                className="btn-primary min-h-11 flex-1 sm:flex-none"
                disabled={(!included.length && !settings.length) || unresolved}
                onClick={() => {
                  publish.reset();
                  setStage('confirm');
                }}
              >
                {t('attendance.shifts.rosterImport.confirm')}
              </button>
            </div>
          </>
        )}
        {stage === 'confirm' && review && (
          <>
            <p>{scopeText}</p>
            <p>
              {t('attendance.shifts.rosterImport.atomic', {
                employees: included.length,
                settings: settings.length,
              })}
            </p>
            {publish.isError && (
              <p role="alert">
                {getErrorMessage(publish.error, t('attendance.shifts.editor.saveFailed'))}
              </p>
            )}
            <div className="flex flex-wrap justify-between gap-2">
              <button
                type="button"
                className="btn-secondary min-h-11 flex-1 sm:flex-none"
                disabled={busy}
                onClick={() => setStage('review')}
              >
                {t('common.back')}
              </button>
              {publish.isError ? (
                <button
                  type="button"
                  className="btn-primary min-h-11 flex-1 sm:flex-none"
                  disabled={busy}
                  onClick={() => setStage('upload')}
                >
                  {t('attendance.shifts.bulk.refresh')}
                </button>
              ) : (
                <button
                  type="button"
                  className="btn-primary min-h-11 flex-1 sm:flex-none"
                  disabled={busy}
                  onClick={() => publish.mutate(review)}
                >
                  {t('attendance.shifts.rosterImport.publishChanges')}
                </button>
              )}
            </div>
          </>
        )}
        {stage === 'published' && (
          <>
            <p role="status">
              {t('attendance.shifts.rosterImport.result', {
                employees: publish.data?.published ?? 0,
                settings: settings.length,
              })}
            </p>
            <button type="button" className="btn-primary min-h-11" onClick={onClose}>
              {t('common.done')}
            </button>
          </>
        )}
      </div>
    </Modal>
  );
}
