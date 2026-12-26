import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  AlertTriangle,
  Camera,
  Loader2,
  LogIn,
  LogOut,
  MapPin,
  MoreVertical,
  Pencil,
  ShieldAlert,
  Smartphone,
  Timer,
  WifiOff,
  X,
} from 'lucide-react';
import {
  createManualAttendance,
  updateAttendanceRecord,
  type AttendanceRecord,
  type AttendanceRecordWithEmployee,
} from '@/api/attendance';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { AttachmentPreview } from '@/components/ui/AttachmentPreview';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import {
  toZonedDateTimeLocalValue,
  zonedDateKey,
  zonedDateTimeLocalToIso,
} from '@/lib/attendance';
import { getErrorMessage } from '@/lib/utils';
import {
  METHOD_CONFIG,
  STATUS_COLORS,
  attMethodLabel,
  attStatusLabel,
  formatDate,
  formatTime,
} from './attendanceHelpers';

export function ManualEntryModal({
  onClose,
  presetEmployee,
  timeZone = 'Asia/Kuala_Lumpur',
}: {
  onClose: () => void;
  presetEmployee?: { id: string; label: string };
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const formId = useId();
  const queryClient = useQueryClient();
  const [form, setForm] = useState({
    employee_id: presetEmployee?.id ?? '',
    check_in_at: toZonedDateTimeLocalValue(new Date(), timeZone),
    check_out_at: '',
    status: 'present',
    notes: '',
  });
  const [error, setError] = useState('');

  const mutation = useMutation({
    mutationFn: createManualAttendance,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['attendance-records'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-summary'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-my'] });
      onClose();
    },
    onError: (e) => setError(getErrorMessage(e, t('attendance.manual.createFailed'))),
  });

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!form.employee_id.trim()) {
      setError(t('attendance.manual.employeeRequired'));
      return;
    }
    const checkInIso = form.check_in_at ? zonedDateTimeLocalToIso(form.check_in_at, timeZone) : null;
    if (!checkInIso) {
      setError(t('attendance.edit.checkInRequired'));
      return;
    }
    const checkOutIso = form.check_out_at ? zonedDateTimeLocalToIso(form.check_out_at, timeZone) : null;
    if (form.check_out_at && !checkOutIso) {
      setError(t('attendance.manual.createFailed'));
      return;
    }
    setError('');
    mutation.mutate({
      employee_id: form.employee_id.trim(),
      check_in_at: checkInIso,
      check_out_at: checkOutIso ?? undefined,
      status: form.status,
      notes: form.notes || undefined,
    });
  };

  return (
    <Modal
      open
      onClose={() => {
        if (!mutation.isPending) onClose();
      }}
      title={t('attendance.manual.title')}
      maxWidth="max-w-md"
      footer={
        <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            disabled={mutation.isPending}
            className="btn-secondary"
          >
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form={formId}
            disabled={mutation.isPending}
            className="btn-primary inline-flex items-center justify-center gap-2"
          >
            {mutation.isPending ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                {t('common.saving')}
              </>
            ) : (
              t('common.save')
            )}
          </button>
        </div>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-4">
        <FormField label={t('common.employee')} required>
          {() =>
            presetEmployee ? (
              <div className="px-3 py-2 bg-gray-50 dark:bg-slate-800 border border-gray-200 dark:border-slate-700 rounded-lg text-sm text-gray-800 dark:text-slate-100">
                {presetEmployee.label}
              </div>
            ) : (
              <EmployeePicker
                value={form.employee_id}
                onChange={(id) => setForm((p) => ({ ...p, employee_id: id }))}
              />
            )
          }
        </FormField>
        <FormField label={t('attendance.manual.checkIn')} required>
          {(aria) => (
            <input
              {...aria}
              type="datetime-local"
              required
              value={form.check_in_at}
              onChange={(e) => setForm((p) => ({ ...p, check_in_at: e.target.value }))}
              className="form-input w-full min-w-0 max-w-full"
            />
          )}
        </FormField>
        <FormField label={t('attendance.manual.checkOutOptional')}>
          {(aria) => (
            <input
              {...aria}
              type="datetime-local"
              min={form.check_in_at || undefined}
              value={form.check_out_at}
              onChange={(e) => setForm((p) => ({ ...p, check_out_at: e.target.value }))}
              className="form-input w-full min-w-0 max-w-full"
            />
          )}
        </FormField>
        <FormField label={t('common.status')}>
          {(aria) => (
            <select
              {...aria}
              value={form.status}
              onChange={(e) =>
                setForm((p) => ({ ...p, status: e.target.value as keyof typeof STATUS_COLORS }))
              }
              className="form-input"
            >
              <option value="present">{attStatusLabel('present')}</option>
              <option value="late">{attStatusLabel('late')}</option>
              <option value="absent">{attStatusLabel('absent')}</option>
              <option value="half_day">{attStatusLabel('half_day')}</option>
            </select>
          )}
        </FormField>
        <FormField label={t('attendance.manual.notesOptional')}>
          {(aria) => (
            <textarea
              {...aria}
              value={form.notes}
              onChange={(e) => setForm((p) => ({ ...p, notes: e.target.value }))}
              rows={2}
              className="form-input resize-none"
            />
          )}
        </FormField>
        {error && (
          <p role="alert" className="text-sm text-red-600 dark:text-red-400 flex items-center gap-1">
            <AlertCircle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
            {error}
          </p>
        )}
      </form>
    </Modal>
  );
}

/** Fields the correction form actually reads. My Attendance history returns
 *  `AttendanceRecord` without employee name/number; the admin Records list
 *  returns the joined projection. */
export type AttendanceEditTarget = Pick<
  AttendanceRecord,
  'id' | 'check_in_at' | 'check_out_at' | 'status' | 'notes'
> & {
  full_name?: string;
  employee_number?: string;
};

export function EditAttendanceModal({
  record,
  onClose,
  timeZone = 'Asia/Kuala_Lumpur',
}: {
  record: AttendanceEditTarget;
  onClose: () => void;
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const formId = useId();
  const queryClient = useQueryClient();
  const initialCheckIn = toZonedDateTimeLocalValue(record.check_in_at, timeZone);
  const initialCheckOut = record.check_out_at ? toZonedDateTimeLocalValue(record.check_out_at, timeZone) : '';
  const [form, setForm] = useState({
    check_in_at: initialCheckIn,
    check_out_at: initialCheckOut,
    status: record.status,
    notes: record.notes ?? '',
    reason: '',
  });
  const [error, setError] = useState('');

  const hadCheckOut = record.check_out_at != null;
  const hadNotes = (record.notes ?? '') !== '';

  const mutation = useMutation({
    mutationFn: () => {
      const checkInChanged = form.check_in_at !== initialCheckIn;
      const checkOutChanged = form.check_out_at !== initialCheckOut;
      const checkInIso = checkInChanged ? zonedDateTimeLocalToIso(form.check_in_at, timeZone) : undefined;
      if (checkInChanged && !checkInIso) {
        return Promise.reject(new Error(t('attendance.edit.checkInRequired')));
      }
      const checkOutIso =
        checkOutChanged && form.check_out_at
          ? zonedDateTimeLocalToIso(form.check_out_at, timeZone)
          : undefined;
      if (checkOutChanged && form.check_out_at && !checkOutIso) {
        return Promise.reject(new Error(t('attendance.edit.updateFailed')));
      }
      return updateAttendanceRecord(record.id, {
        ...(checkInChanged ? { check_in_at: checkInIso ?? undefined } : {}),
        ...(checkOutChanged && form.check_out_at ? { check_out_at: checkOutIso ?? undefined } : {}),
        status: form.status,
        notes: form.notes || undefined,
        clear_check_out: hadCheckOut && !form.check_out_at ? true : undefined,
        clear_notes: hadNotes && !form.notes ? true : undefined,
        reason: form.reason.trim(),
      });
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['attendance-records'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-summary'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-my'] });
      onClose();
    },
    onError: (e) => setError(getErrorMessage(e, t('attendance.edit.updateFailed'))),
  });

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const checkInIso = form.check_in_at ? zonedDateTimeLocalToIso(form.check_in_at, timeZone) : null;
    if (!checkInIso) {
      setError(t('attendance.edit.checkInRequired'));
      return;
    }
    if (!form.reason.trim()) {
      setError(t('attendance.edit.reasonRequired'));
      return;
    }
    setError('');
    mutation.mutate();
  };

  return (
    <Modal
      open
      onClose={() => {
        if (!mutation.isPending) {
          onClose();
        }
      }}
      title={t('attendance.edit.title')}
      maxWidth="max-w-md"
      footer={
        <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            disabled={mutation.isPending}
            className="btn-secondary w-full sm:w-auto"
          >
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form={formId}
            disabled={mutation.isPending}
            className="btn-primary w-full sm:w-auto"
          >
            {mutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
            {mutation.isPending ? t('common.saving') : t('common.saveChanges')}
          </button>
        </div>
      }
    >
      {(record.full_name || record.employee_number) && (
        <p className="text-sm text-[var(--muted-foreground)] -mt-2 mb-4">
          {record.full_name}
          {record.full_name && record.employee_number
            ? ` (${record.employee_number})`
            : record.employee_number}
        </p>
      )}
      <form id={formId} onSubmit={handleSubmit} className="space-y-4">
        <FormField label={t('attendance.manual.checkIn')} required>
          {(aria) => (
            <input
              {...aria}
              type="datetime-local"
              required
              value={form.check_in_at}
              onChange={(e) => setForm((p) => ({ ...p, check_in_at: e.target.value }))}
              className="form-input w-full min-w-0 max-w-full"
            />
          )}
        </FormField>
        <div>
          <FormField label={t('attendance.manual.checkOut')}>
            {(aria) => (
              <div className="flex items-center gap-2">
                <input
                  {...aria}
                  type="datetime-local"
                  value={form.check_out_at}
                  min={form.check_in_at || undefined}
                  onChange={(e) => setForm((p) => ({ ...p, check_out_at: e.target.value }))}
                  className="form-input flex-1 w-full min-w-0 max-w-full"
                />
                {form.check_out_at && (
                  <button
                    type="button"
                    onClick={() => setForm((p) => ({ ...p, check_out_at: '' }))}
                    className="btn-secondary shrink-0"
                    title={t('attendance.edit.clearCheckOut')}
                    aria-label={t('attendance.edit.clearCheckOut')}
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                    <span className="hidden sm:inline">{t('attendance.edit.clearCheckOut')}</span>
                  </button>
                )}
              </div>
            )}
          </FormField>
          {hadCheckOut && !form.check_out_at && (
            <p className="mt-1 text-xs text-amber-600 dark:text-amber-400 flex items-center gap-1">
              <AlertTriangle className="w-3 h-3 shrink-0" aria-hidden="true" />
              {t('attendance.edit.reopenWarning')}
            </p>
          )}
        </div>
        <FormField label={t('common.status')}>
          {(aria) => (
            <select
              {...aria}
              value={form.status}
              onChange={(e) =>
                setForm((p) => ({ ...p, status: e.target.value as keyof typeof STATUS_COLORS }))
              }
              className="form-input"
            >
              <option value="present">{attStatusLabel('present')}</option>
              <option value="late">{attStatusLabel('late')}</option>
              <option value="absent">{attStatusLabel('absent')}</option>
              <option value="half_day">{attStatusLabel('half_day')}</option>
            </select>
          )}
        </FormField>
        <FormField label={t('common.notes')}>
          {(aria) => (
            <textarea
              {...aria}
              value={form.notes}
              onChange={(e) => setForm((p) => ({ ...p, notes: e.target.value }))}
              rows={2}
              className="form-input resize-none"
            />
          )}
        </FormField>
        <FormField
          label={t('attendance.edit.reason')}
          required
          hint={t('attendance.edit.reasonNote')}
        >
          {(aria) => (
            <input
              {...aria}
              type="text"
              required
              value={form.reason}
              onChange={(e) => setForm((p) => ({ ...p, reason: e.target.value }))}
              placeholder={t('attendance.edit.reasonPlaceholder')}
              maxLength={400}
              className="form-input"
            />
          )}
        </FormField>
        {error && (
          <p role="alert" className="text-sm text-red-600 dark:text-red-400 flex items-center gap-1.5">
            <AlertCircle className="w-4 h-4 shrink-0" aria-hidden="true" />
            {error}
          </p>
        )}
      </form>
    </Modal>
  );
}

/**
 * One attendance record as a card. The nine-column table needs ~1000px, so on
 * anything narrower it became a horizontal scroller where Status, Location and
 * the edit control sat off-screen — invisible unless you thought to swipe the
 * table sideways. Same fields, stacked.
 */
export function RecordCard({
  record: r,
  canEdit,
  onEdit,
  onViewPhotos,
  timeZone = 'Asia/Kuala_Lumpur',
}: {
  record: AttendanceRecordWithEmployee;
  canEdit: boolean;
  onEdit: () => void;
  onViewPhotos?: () => void;
  timeZone?: string;
}) {
  const { t } = useTranslation();
  const statusCfg = STATUS_COLORS[r.status as keyof typeof STATUS_COLORS];
  const methodCfg = METHOD_CONFIG[r.method as keyof typeof METHOD_CONFIG];
  const MethodIcon = methodCfg?.icon ?? MoreVertical;
  const isAbsentPlaceholder = r.status === 'absent';
  const overnightOut =
    !isAbsentPlaceholder &&
    Boolean(r.check_out_at) &&
    zonedDateKey(r.check_out_at as string, timeZone) > zonedDateKey(r.check_in_at, timeZone);
  const hasPhotoInfo = Boolean(
    r.check_in_photo_url || r.check_out_photo_url || r.check_in_photo_purged_at || r.check_out_photo_purged_at,
  );

  return (
    <div className="p-4">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="font-medium text-[var(--foreground)] line-clamp-2">{r.full_name}</p>
          <p className="text-xs text-[var(--muted-foreground)] truncate">
            {r.employee_number} · {formatDate(r.check_in_at, timeZone)}
          </p>
        </div>
        {canEdit && (
          <button
            type="button"
            onClick={onEdit}
            className="-mr-1 -mt-1 min-h-11 min-w-11 shrink-0 flex items-center justify-center rounded-lg text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            title={t('attendance.records.editRecord')}
            aria-label={`${t('attendance.records.editRecord')} \u2014 ${r.full_name}`}
          >
            <Pencil className="w-4 h-4" aria-hidden="true" />
          </button>
        )}
      </div>

      {(statusCfg || r.is_outside_geofence || r.is_offsite_network || (r.early_leave_minutes ?? 0) > 0 || (r.anomaly_flags?.length ?? 0) > 0) && (
        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          {statusCfg && (
            <span className={`px-2.5 py-0.5 rounded-full text-xs font-medium ${statusCfg}`}>
              {attStatusLabel(r.status)}
            </span>
          )}
          {r.early_leave_minutes != null && r.early_leave_minutes > 0 && (
            <span className="px-2.5 py-0.5 rounded-full text-xs font-medium bg-orange-50 text-orange-700 dark:bg-orange-500/15 dark:text-orange-300">
              {t('attendance.records.earlyLeave', { minutes: r.early_leave_minutes })}
            </span>
          )}
          {r.is_outside_geofence && (
            <span
              title={t('attendance.records.outsideGeofence')}
              className="inline-flex items-center gap-1 rounded-full bg-amber-50 dark:bg-amber-500/15 px-2 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-300"
            >
              <AlertTriangle className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{t('attendance.records.outsideGeofence')}</span>
            </span>
          )}
          {r.is_offsite_network && (
            <span
              title={t('attendance.records.offsiteNetwork')}
              className="inline-flex items-center gap-1 rounded-full bg-amber-50 dark:bg-amber-500/15 px-2 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-300"
            >
              <WifiOff className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{t('attendance.records.offsiteNetwork')}</span>
            </span>
          )}
          {r.anomaly_flags?.map((flag) => (
            <span
              key={flag}
              className="badge badge-danger"
            >
              <ShieldAlert className="w-3 h-3" aria-hidden="true" />
              <span>{t(`attendance.anomalies.flags.${flag}`, { defaultValue: flag })}</span>
            </span>
          ))}
        </div>
      )}

      <div className="mt-3 grid grid-cols-2 gap-3">
        <div>
          <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--muted-foreground)]">
            {t('attendance.records.checkIn')}
          </p>
          <p className="mt-0.5 flex items-center gap-1.5 text-sm tabular-nums text-[var(--foreground)]">
            <LogIn className="w-3.5 h-3.5 shrink-0 text-emerald-500 dark:text-emerald-400" aria-hidden="true" />
            {isAbsentPlaceholder ? '—' : formatTime(r.check_in_at, timeZone)}
          </p>
        </div>
        <div>
          <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--muted-foreground)]">
            {t('attendance.records.checkOut')}
          </p>
          <p className="mt-0.5 flex items-center gap-1.5 text-sm tabular-nums text-[var(--foreground)]">
            <LogOut className="w-3.5 h-3.5 shrink-0 text-[var(--muted-foreground)]" aria-hidden="true" />
            {isAbsentPlaceholder ? '—' : formatTime(r.check_out_at, timeZone)}
            {overnightOut && (
              <span className="badge badge-neutral !rounded !px-1 !py-px !text-[10px]">
                {t('attendance.records.nextDay')}
              </span>
            )}
          </p>
        </div>
      </div>

      {r.notes && (
        <p className="mt-2 text-xs text-[var(--muted-foreground)] line-clamp-2">{r.notes}</p>
      )}

      <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-xs">
        <span className="tabular-nums text-[var(--muted-foreground)]">
          {r.hours_worked != null
            ? t('attendance.hoursShort', { value: Number(r.hours_worked).toFixed(1) })
            : '—'}
          {r.overtime_hours != null && Number(r.overtime_hours) > 0 && (
            <span className="ml-1 text-amber-600 dark:text-amber-400 font-medium">
              <Timer className="w-3 h-3 inline" aria-hidden="true" />{' '}
              {t('attendance.hoursOtShort', { value: Number(r.overtime_hours).toFixed(1) })}
            </span>
          )}
        </span>
        <span className={`flex items-center gap-1.5 ${methodCfg?.color ?? 'text-[var(--muted-foreground)]'}`}>
          <MethodIcon className="w-3.5 h-3.5" aria-hidden="true" />
          <span className="font-medium">{methodCfg ? attMethodLabel(r.method) : r.method}</span>
        </span>
        {r.latitude && r.longitude && (
          <a
            href={`https://maps.google.com/?q=${r.latitude},${r.longitude}`}
            target="_blank"
            rel="noopener noreferrer"
            className="min-h-11 sm:min-h-9 inline-flex items-center gap-1 text-sky-600 dark:text-sky-400 hover:text-sky-700 dark:hover:text-sky-300 hover:underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          >
            <MapPin className="w-3.5 h-3.5" aria-hidden="true" />
            {t('attendance.records.checkInLocation')}
          </a>
        )}
        {r.checkout_latitude && r.checkout_longitude && (
          <a
            href={`https://maps.google.com/?q=${r.checkout_latitude},${r.checkout_longitude}`}
            target="_blank"
            rel="noopener noreferrer"
            className="min-h-11 sm:min-h-9 inline-flex items-center gap-1 text-[var(--accent-1)] hover:underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          >
            <MapPin className="w-3.5 h-3.5" aria-hidden="true" />
            {t('attendance.records.checkOutLocation')}
          </a>
        )}
        {r.check_in_device_label && (
          <span className="inline-flex items-center gap-1 text-[var(--muted-foreground)]">
            <Smartphone className="w-3 h-3" aria-hidden="true" />
            {r.check_in_device_label}
          </span>
        )}
        {hasPhotoInfo && onViewPhotos && (
          <button
            type="button"
            onClick={onViewPhotos}
            className="min-h-11 sm:min-h-9 inline-flex items-center gap-1 text-[var(--accent-1)] hover:underline font-medium rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          >
            <Camera className="w-3.5 h-3.5" aria-hidden="true" />
            {t('attendance.photo.viewPhotos')}
          </button>
        )}
      </div>
    </div>
  );
}

export function AttendancePhotoModal({
  record,
  timeZone = 'Asia/Kuala_Lumpur',
  onClose,
}: {
  record: AttendanceRecordWithEmployee;
  timeZone?: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const statusCfg = STATUS_COLORS[record.status as keyof typeof STATUS_COLORS];

  return (
    <Modal
      open
      onClose={onClose}
      title={`${t('attendance.photo.modalTitle')} — ${record.full_name}`}
      maxWidth="max-w-lg"
      footer={
        <div className="flex justify-end">
          <button type="button" onClick={onClose} className="btn-secondary w-full sm:w-auto">
            {t('common.close')}
          </button>
        </div>
      }
    >
      <div className="space-y-5">
        <div className="surface-panel bg-[var(--surface-subtle)]/60 p-3 text-xs space-y-1.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-medium text-[var(--foreground)]">
              {record.employee_number} · {attMethodLabel(record.method)}
            </span>
            {statusCfg && (
              <span className={`px-2 py-0.5 rounded-full font-medium ${statusCfg}`}>
                {attStatusLabel(record.status)}
              </span>
            )}
          </div>
          <div className="text-[var(--muted-foreground)] tabular-nums">
            {formatDate(record.check_in_at, timeZone)} · {formatTime(record.check_in_at, timeZone)}
            {record.check_out_at ? ` – ${formatTime(record.check_out_at, timeZone)}` : ''}
          </div>
          {record.anomaly_flags && record.anomaly_flags.length > 0 && (
            <div className="flex flex-wrap gap-1 pt-1">
              {record.anomaly_flags.map((flag) => (
                <span
                  key={flag}
                  className="badge badge-danger !text-[11px]"
                >
                  <ShieldAlert className="w-3 h-3" aria-hidden="true" />
                  {t(`attendance.anomalies.flags.${flag}`, { defaultValue: flag })}
                </span>
              ))}
            </div>
          )}
        </div>
        <div>
          <p className="text-xs font-semibold uppercase tracking-wider text-[var(--muted-foreground)] mb-2">
            {t('attendance.records.checkIn')}
          </p>
          {record.check_in_photo_url ? (
            <AttachmentPreview url={record.check_in_photo_url} name={t('attendance.photo.checkInTitle')} />
          ) : record.check_in_photo_purged_at ? (
            <p className="text-sm text-[var(--muted-foreground)]">
              {t('attendance.photo.purgedNotice')}
            </p>
          ) : (
            <p className="text-sm text-[var(--subtle-foreground)]">—</p>
          )}
        </div>

        <div>
          <p className="text-xs font-semibold uppercase tracking-wider text-[var(--muted-foreground)] mb-2">
            {t('attendance.records.checkOut')}
          </p>
          {record.check_out_photo_url ? (
            <AttachmentPreview url={record.check_out_photo_url} name={t('attendance.photo.checkOutTitle')} />
          ) : record.check_out_photo_purged_at ? (
            <p className="text-sm text-[var(--muted-foreground)]">
              {t('attendance.photo.purgedNotice')}
            </p>
          ) : (
            <p className="text-sm text-[var(--subtle-foreground)]">—</p>
          )}
        </div>
      </div>
    </Modal>
  );
}
