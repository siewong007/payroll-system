import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Paperclip, X, AlertTriangle, Loader2 } from 'lucide-react';
import { getLeaveBalances, createLeaveRequest, uploadFile, getPortalHolidays, getPortalWorkingDays, getPortalWorkingDayConfig } from '@/api/portal';
import { getErrorMessage } from '@/lib/utils';
import { PageHeader } from '@/components/ui/PageHeader';
import type { Employee, HalfDaySession, LeaveBalance, LeaveType } from '@/types';
import { countCalendarDaysBetween, countWorkingDaysBetween, getLeaveEligibility, parseLocalDate, syncLeaveEndDate, workingDaysOfWeekFromConfig } from './leaveUtils';

export function ApplyLeaveForm({
  leaveTypes,
  balances,
  profile,
  onClose,
}: {
  leaveTypes: LeaveType[];
  balances: LeaveBalance[];
  profile: Employee | undefined;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [form, setForm] = useState({
    leave_type_id: '',
    start_date: '',
    end_date: '',
    days: 1,
    reason: '',
    attachment_url: '',
    attachment_name: '',
  });
  const [halfDay, setHalfDay] = useState(false);
  const [halfDaySession, setHalfDaySession] = useState<HalfDaySession>('am');
  const [daysManuallyEdited, setDaysManuallyEdited] = useState(false);
  const [attachmentFile, setAttachmentFile] = useState<File | null>(null);
  const [attachmentPreview, setAttachmentPreview] = useState('');
  const [error, setError] = useState('');
  const errorRef = useRef<HTMLDivElement>(null);
  const [success, setSuccess] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const startYear = form.start_date ? parseLocalDate(form.start_date).getFullYear() : new Date().getFullYear();
  const endYear = form.end_date ? parseLocalDate(form.end_date).getFullYear() : startYear;

  const { data: holidaysStart = [] } = useQuery({
    queryKey: ['portal-holidays', startYear],
    queryFn: () => getPortalHolidays(startYear),
  });
  const { data: holidaysEnd = [] } = useQuery({
    queryKey: ['portal-holidays', endYear],
    queryFn: () => getPortalHolidays(endYear),
    enabled: endYear !== startYear,
  });

  const holidayDates = useMemo(() => {
    const dates = new Set<string>();
    for (const h of holidaysStart) dates.add(h.date.slice(0, 10));
    for (const h of holidaysEnd) dates.add(h.date.slice(0, 10));
    return dates;
  }, [holidaysStart, holidaysEnd]);

  const { data: workingDayConfig = [] } = useQuery({
    queryKey: ['portal-working-day-config'],
    queryFn: getPortalWorkingDayConfig,
  });
  const workingDaysOfWeek = useMemo(
    () => workingDaysOfWeekFromConfig(workingDayConfig),
    [workingDayConfig],
  );

  const selectedType = useMemo(
    () => leaveTypes.find((lt) => lt.id === form.leave_type_id),
    [leaveTypes, form.leave_type_id],
  );
  const isCalendarDays = selectedType?.count_mode === 'calendar_days';

  const calculatedWorkingDays = useMemo(
    () =>
      isCalendarDays
        ? countCalendarDaysBetween(form.start_date, form.end_date)
        : countWorkingDaysBetween(form.start_date, form.end_date, holidayDates, workingDaysOfWeek),
    [isCalendarDays, form.start_date, form.end_date, holidayDates, workingDaysOfWeek],
  );

  const validDateRange = Boolean(
    form.start_date &&
      form.end_date &&
      parseLocalDate(form.end_date) >= parseLocalDate(form.start_date),
  );

  const { data: serverWorkingDays } = useQuery({
    queryKey: ['portal-working-days', form.start_date, form.end_date, form.leave_type_id],
    queryFn: () => getPortalWorkingDays(form.start_date, form.end_date, form.leave_type_id || undefined),
    enabled: validDateRange,
  });

  const effectiveWorkingDays = serverWorkingDays?.working_days ?? calculatedWorkingDays;

  useEffect(() => {
    if (!validDateRange) return;
    if (effectiveWorkingDays !== 1) {
      setHalfDay(false);
    }
    if (!daysManuallyEdited) {
      setForm((prev) => ({
        ...prev,
        days: effectiveWorkingDays > 0 ? (effectiveWorkingDays === 1 && halfDay ? 0.5 : effectiveWorkingDays) : 0,
      }));
    }
  }, [validDateRange, effectiveWorkingDays, halfDay, daysManuallyEdited]);

  useEffect(() => {
    return () => {
      if (attachmentPreview) {
        URL.revokeObjectURL(attachmentPreview);
      }
    };
  }, [attachmentPreview]);

  useEffect(() => {
    if (error) {
      errorRef.current?.scrollIntoView?.({ behavior: 'smooth', block: 'nearest' });
    }
  }, [error]);

  const currentYear = new Date().getFullYear();
  const { data: yearBalances } = useQuery({
    queryKey: ['leave-balances', startYear],
    queryFn: () => getLeaveBalances(startYear),
    enabled: startYear !== currentYear,
  });
  const effectiveBalances = startYear !== currentYear && yearBalances ? yearBalances : balances;

  const selectedBalance = useMemo(
    () => effectiveBalances.find((b) => b.leave_type_id === form.leave_type_id),
    [effectiveBalances, form.leave_type_id],
  );
  const eligibility = useMemo(
    () => (selectedType ? getLeaveEligibility(selectedType.name, profile) : { eligible: true }),
    [selectedType, profile],
  );
  const effectiveCarryForward = selectedBalance
    ? Number(selectedBalance.available_carried_forward ?? selectedBalance.carried_forward)
    : 0;
  const availableDays = selectedBalance
    ? Number(selectedBalance.entitled_days) + effectiveCarryForward - Number(selectedBalance.taken_days) - Number(selectedBalance.pending_days)
    : null;

  const mutation = useMutation({
    mutationFn: async (data: typeof form) => {
      let attachmentUrl = data.attachment_url || undefined;
      let attachmentName = data.attachment_name || undefined;

      if (attachmentFile) {
        const uploaded = await uploadFile(attachmentFile);
        attachmentUrl = uploaded.url;
        attachmentName = uploaded.file_name;
      }

      return createLeaveRequest({
        leave_type_id: data.leave_type_id,
        start_date: data.start_date,
        end_date: data.end_date,
        days: data.days,
        reason: data.reason || undefined,
        attachment_url: attachmentUrl,
        attachment_name: attachmentName,
        ...(halfDay && data.days === 0.5 ? { half_day_session: halfDaySession } : {}),
      });
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['leave-requests'] });
      queryClient.invalidateQueries({ queryKey: ['leave-balances'] });
      setSuccess(true);
      setTimeout(() => onClose(), 1200);
    },
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('portal.leave.submitFailed')));
    },
  });

  const syncDatesAndDays = (start: string, end: string, changed: 'start' | 'end') => {
    setDaysManuallyEdited(false);
    const synced = syncLeaveEndDate(start, end, changed);
    const working = isCalendarDays
      ? countCalendarDaysBetween(synced.start, synced.end)
      : countWorkingDaysBetween(synced.start, synced.end, holidayDates, workingDaysOfWeek);
    if (working !== 1) {
      setHalfDay(false);
    }
    setForm((prev) => ({
      ...prev,
      start_date: synced.start,
      end_date: synced.end,
      days: working > 0 ? (working === 1 && halfDay ? 0.5 : working) : 0,
    }));
  };

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.currentTarget.value = '';
    if (file) {
      if (attachmentPreview) URL.revokeObjectURL(attachmentPreview);
      setAttachmentFile(file);
      setAttachmentPreview(file.type.startsWith('image/') ? URL.createObjectURL(file) : '');
      setForm((prev) => ({ ...prev, attachment_name: file.name }));
    }
  };

  const handleSubmit = () => {
    setError('');
    if (!form.leave_type_id) { setError(t('portal.leave.typeRequired')); return; }
    if (!form.start_date || !form.end_date) { setError(t('portal.leave.datesRequired')); return; }
    if (parseLocalDate(form.end_date) < parseLocalDate(form.start_date)) { setError(t('portal.leave.endAfterStart')); return; }
    if (effectiveWorkingDays === 0 && !daysManuallyEdited) { setError(t('portal.leave.noWorkingDays')); return; }
    if (form.days <= 0) { setError(t('portal.leave.daysPositive')); return; }
    if (selectedType?.requires_attachment && !attachmentFile && !form.attachment_url) {
      setError(t('portal.leave.attachmentRequired'));
      return;
    }
    mutation.mutate(form);
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        handleSubmit();
      }}
      className="space-y-6"
    >
      <div className="flex items-center gap-3 sm:gap-4">
        <button type="button" onClick={onClose} aria-label={t('common.goBack')} className="btn-secondary min-h-11 min-w-11 !px-3 !py-2 shrink-0">
          <ArrowLeft className="w-4 h-4" aria-hidden="true" />
        </button>
        <PageHeader className="mb-0 flex-1 min-w-0" title={t('portal.leave.apply')} subtitle={t('portal.leave.applySubtitle')} />
      </div>

      {error && (
        <div ref={errorRef} role="alert" className="p-4 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/30">
          {error}
        </div>
      )}
      {success && (
        <div role="status" className="p-4 bg-emerald-50 dark:bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 text-sm rounded-xl border border-emerald-100 dark:border-emerald-500/30">
          {t('portal.leave.submitted')}
        </div>
      )}

      <div className="card !p-0 divide-y divide-gray-100 dark:divide-slate-800">
        <div className="p-4 sm:p-6 lg:p-8">
          <div className="section-header">
            <span className="section-number">1</span>
            <span className="section-title">{t('portal.leave.sections.type')}</span>
          </div>
          <div className="max-w-md space-y-3">
            <div>
              <label className="form-label" htmlFor="leave-type">{t('portal.leave.selectType')} *</label>
              <select
                id="leave-type"
                required
                value={form.leave_type_id}
                onChange={(e) => setForm((prev) => ({ ...prev, leave_type_id: e.target.value }))}
                className="form-input"
              >
                <option value="">{t('portal.leave.chooseType')}</option>
                {leaveTypes.map((lt) => {
                  const b = effectiveBalances.find((row) => row.leave_type_id === lt.id);
                  const rem = b
                    ? Number(b.entitled_days) + Number(b.available_carried_forward ?? b.carried_forward) - Number(b.taken_days) - Number(b.pending_days)
                    : null;
                  return (
                    <option key={lt.id} value={lt.id}>
                      {rem !== null ? `${lt.name} (${rem})` : lt.name}
                    </option>
                  );
                })}
              </select>
            </div>
            {selectedType && !eligibility.eligible && (
              <div role="status" className="flex items-start gap-2 rounded-xl bg-amber-50 dark:bg-amber-500/10 border border-amber-200 dark:border-amber-500/30 p-3 text-xs text-amber-800 dark:text-amber-300">
                <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
                <span>{eligibility.reason}</span>
              </div>
            )}
            {selectedType && eligibility.eligible && availableDays !== null && (
              <p className="text-xs font-medium text-[var(--accent-1)] tabular-nums">
                {t('portal.leave.availableBalance', { count: availableDays })}
              </p>
            )}
          </div>
        </div>

        <div className="p-4 sm:p-6 lg:p-8">
          <div className="section-header">
            <span className="section-number">2</span>
            <span className="section-title">{t('portal.leave.sections.period')}</span>
          </div>
          <div className="space-y-4 max-w-2xl">
            <div className="grid grid-cols-1 md:grid-cols-3 gap-4 sm:gap-6">
              <div>
                <label className="form-label" htmlFor="leave-start">{t('portal.leave.fields.startDate')} *</label>
                <input
                  id="leave-start"
                  type="date"
                  required
                  value={form.start_date}
                  onChange={(e) => syncDatesAndDays(e.target.value, form.end_date, 'start')}
                  className="form-input min-w-0 max-w-full tabular-nums"
                />
              </div>
              <div>
                <label className="form-label" htmlFor="leave-end">{t('portal.leave.fields.endDate')} *</label>
                <input
                  id="leave-end"
                  type="date"
                  required
                  value={form.end_date}
                  onChange={(e) => syncDatesAndDays(form.start_date, e.target.value, 'end')}
                  className="form-input min-w-0 max-w-full tabular-nums"
                />
              </div>
              <div>
                <label className="form-label" htmlFor="leave-days">{t('portal.leave.fields.numDays')}</label>
                <input
                  id="leave-days"
                  type="number"
                  inputMode="decimal"
                  step="0.5"
                  min="0.5"
                  value={form.days}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    setDaysManuallyEdited(true);
                    setHalfDay(v === 0.5 && effectiveWorkingDays === 1);
                    setForm((prev) => ({ ...prev, days: v }));
                  }}
                  className="form-input tabular-nums"
                />
              </div>
            </div>
            {validDateRange && (
              <div className="flex flex-wrap items-center justify-between gap-3 text-xs text-gray-500 dark:text-slate-400">
                <span className="tabular-nums">
                  {t(isCalendarDays ? 'portal.leave.calendarDaysHint' : 'portal.leave.workingDaysHint', {
                    count: effectiveWorkingDays,
                  })}
                </span>
                {effectiveWorkingDays === 1 && !isCalendarDays && (
                  <div className="flex flex-wrap items-center gap-3">
                    <label className="min-h-11 sm:min-h-9 inline-flex items-center gap-2 font-medium text-gray-700 dark:text-slate-200 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={halfDay}
                        onChange={(e) => {
                          const checked = e.target.checked;
                          setHalfDay(checked);
                          setForm((prev) => ({ ...prev, days: checked ? 0.5 : 1 }));
                        }}
                        className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)] focus:ring-[var(--ring)]"
                      />
                      {t('portal.leave.halfDay')}
                    </label>
                    {halfDay && (
                      <div className="inline-flex rounded-lg border border-gray-200 dark:border-slate-700 overflow-hidden" role="group" aria-label={t('portal.leave.halfDaySession')}>
                        {(['am', 'pm'] as const).map((sess) => (
                          <button
                            key={sess}
                            type="button"
                            aria-pressed={halfDaySession === sess}
                            onClick={() => setHalfDaySession(sess)}
                            className={`px-2.5 py-1 text-xs font-medium ${
                              halfDaySession === sess
                                ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                                : 'bg-white dark:bg-slate-800 text-gray-600 dark:text-slate-300'
                            }`}
                          >
                            {t(`portal.leave.session_${sess}`)}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        <div className="p-4 sm:p-6 lg:p-8">
          <div className="section-header">
            <span className="section-number">3</span>
            <span className="section-title">{t('portal.leave.sections.details')}</span>
          </div>
          <div className="space-y-5 max-w-2xl">
            <div>
              <label className="form-label" htmlFor="leave-reason">{t('common.reason')}</label>
              <textarea
                id="leave-reason"
                value={form.reason}
                onChange={(e) => setForm((prev) => ({ ...prev, reason: e.target.value }))}
                rows={3}
                className="form-input"
                placeholder={t('portal.leave.reasonPlaceholder')}
              />
            </div>
            <div>
              <span className="form-label">
                {t('common.attachment')}
                {selectedType?.requires_attachment ? ' *' : ''}
              </span>
              <div className="flex items-center gap-2 sm:gap-3 min-w-0">
                <label className="min-h-11 sm:min-h-10 min-w-0 flex-1 flex items-center gap-2 px-3 sm:px-4 py-2.5 bg-gray-50 dark:bg-slate-800 border border-gray-200 dark:border-slate-700 rounded-lg text-sm text-gray-600 dark:text-slate-200 hover:bg-gray-100 dark:hover:bg-slate-700 cursor-pointer transition-all-fast focus-within:ring-2 focus-within:ring-[var(--ring)]">
                  <Paperclip className="w-4 h-4 shrink-0" aria-hidden="true" />
                  <span className="truncate min-w-0 flex-1">{form.attachment_name || t('common.chooseFile')}</span>
                  <input ref={fileInputRef} id="leave-attachment" type="file" onChange={handleFileChange} accept=".pdf,.jpg,.jpeg,.png,.doc,.docx" className="sr-only" />
                </label>
                {form.attachment_name && (
                  <button
                    type="button"
                    aria-label={t('common.removeFile')}
                    onClick={() => {
                      if (fileInputRef.current) fileInputRef.current.value = '';
                      setForm((prev) => ({ ...prev, attachment_url: '', attachment_name: '' }));
                      setAttachmentFile(null);
                      if (attachmentPreview) {
                        URL.revokeObjectURL(attachmentPreview);
                        setAttachmentPreview('');
                      }
                    }}
                    className="shrink-0 min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-400 rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                  </button>
                )}
              </div>
              {attachmentPreview && (
                <img
                  src={attachmentPreview}
                  alt={form.attachment_name}
                  className="mt-3 h-24 w-24 object-cover rounded-lg border border-gray-200 dark:border-slate-700"
                />
              )}
              <p className="text-xs text-gray-500 dark:text-slate-400 mt-1.5">{t('portal.leave.attachmentHint')}</p>
            </div>
          </div>
        </div>
      </div>

      <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-3">
        <button type="button" onClick={onClose} disabled={mutation.isPending} className="btn-secondary">{t('common.cancel')}</button>
        <button type="submit" disabled={mutation.isPending || success} className="btn-primary">
          {mutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
          {mutation.isPending ? t('common.submitting') : success ? t('portal.leave.submittedShort') : t('portal.leave.submit')}
        </button>
      </div>
    </form>
  );
}
