import { useEffect, useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Loader2 } from 'lucide-react';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { useCodeItems } from '@/hooks/useCodeItems';
import type { Holiday, CreateHolidayRequest } from '@/types';
import { HOLIDAY_TYPE_VALUES, emptyHolidayForm } from './calendarUtils';

export function HolidayModal({
  open,
  holiday,
  defaultDate,
  onClose,
  onSave,
  isLoading,
  serverError,
}: {
  open: boolean;
  holiday: Holiday | null;
  defaultDate?: string;
  onClose: () => void;
  onSave: (data: CreateHolidayRequest | Partial<CreateHolidayRequest>) => void;
  isLoading: boolean;
  serverError: string;
}) {
  const { t } = useTranslation();
  const formId = useId();
  const stateListId = useId();
  const { getGroup } = useCodeItems(['MY_STATE']);
  const [form, setForm] = useState<CreateHolidayRequest>(() => emptyHolidayForm(holiday, defaultDate));
  const [validationError, setValidationError] = useState('');

  useEffect(() => {
    if (!open) return;
    setForm(emptyHolidayForm(holiday, defaultDate));
    setValidationError('');
  }, [defaultDate, holiday, open]);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmedName = form.name.trim();
    if (!trimmedName || !form.date) {
      setValidationError(t('calendar.holidayRequired'));
      return;
    }
    setValidationError('');
    if (holiday) {
      const updatePayload: Partial<CreateHolidayRequest> = {
        name: trimmedName,
        holiday_type: form.holiday_type,
        description: form.description?.trim() || '',
        is_recurring: form.is_recurring,
        state: form.state?.trim() || '',
      };
      // Virtual occurrences of a recurring holiday carry the queried year's date;
      // omitting `date` when unchanged preserves the original DB anchor date.
      if (form.date !== holiday.date) {
        updatePayload.date = form.date;
      }
      onSave(updatePayload);
      return;
    }
    onSave({
      ...form,
      name: trimmedName,
      description: form.description?.trim() || '',
      state: form.state?.trim() || '',
    });
  };

  const displayError = validationError || serverError;

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!isLoading) onClose();
      }}
      title={holiday ? t('calendar.editHoliday') : t('calendar.addHoliday')}
      footer={
        <div className="flex flex-col-reverse sm:flex-row justify-end gap-2">
          <button
            type="button"
            disabled={isLoading}
            onClick={onClose}
            className="btn-secondary w-full sm:w-auto disabled:opacity-50"
          >
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form={formId}
            disabled={isLoading}
            className="btn-primary w-full sm:w-auto disabled:opacity-50"
          >
            {isLoading && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
            {isLoading ? t('common.saving') : holiday ? t('common.update') : t('common.create')}
          </button>
        </div>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-4">
        {displayError && (
          <div role="alert" className="rounded-lg border border-red-200 dark:border-red-500/30 bg-red-50 dark:bg-red-500/10 px-3 py-2 text-sm text-red-700 dark:text-red-300">
            {displayError}
          </div>
        )}
        <FormField label={t('common.name')} required>
          {(aria) => (
            <input
              {...aria}
              value={form.name}
              onChange={(e) => setForm((prev) => ({ ...prev, name: e.target.value }))}
              required
              className="form-input"
              placeholder={t('calendar.namePlaceholder')}
            />
          )}
        </FormField>
        <FormField label={t('common.date')} required>
          {(aria) => (
            <input
              {...aria}
              type="date"
              value={form.date}
              onChange={(e) => setForm((prev) => ({ ...prev, date: e.target.value }))}
              required
              className="form-input min-w-0 max-w-full tabular-nums"
            />
          )}
        </FormField>
        <FormField label={t('calendar.type')}>
          {(aria) => (
            <select
              {...aria}
              value={form.holiday_type ?? 'public_holiday'}
              onChange={(e) => setForm((prev) => ({ ...prev, holiday_type: e.target.value }))}
              className="form-input"
            >
              {HOLIDAY_TYPE_VALUES.map((v) => (
                <option key={v} value={v}>{t(`enums.holidayType.${v}`)}</option>
              ))}
            </select>
          )}
        </FormField>
        <FormField label={t('common.description')}>
          {(aria) => (
            <input
              {...aria}
              value={form.description ?? ''}
              onChange={(e) => setForm((prev) => ({ ...prev, description: e.target.value }))}
              className="form-input"
              placeholder={t('teams.descriptionPlaceholder')}
            />
          )}
        </FormField>
        <FormField label={t('calendar.stateOptional')}>
          {(aria) => (
            <>
              <input
                {...aria}
                list={stateListId}
                value={form.state ?? ''}
                onChange={(e) => setForm((prev) => ({ ...prev, state: e.target.value }))}
                className="form-input"
                placeholder={t('calendar.statePlaceholder')}
              />
              <datalist id={stateListId}>
                {getGroup('MY_STATE').map((state) => (
                  <option key={state.id} value={state.label} />
                ))}
              </datalist>
            </>
          )}
        </FormField>
        <label className="flex items-center gap-2 min-h-11 sm:min-h-0 cursor-pointer">
          <input
            type="checkbox"
            checked={Boolean(form.is_recurring)}
            onChange={(e) => setForm((prev) => ({ ...prev, is_recurring: e.target.checked }))}
            className="h-4 w-4 rounded border-[var(--border-strong)] accent-[var(--accent-1)]"
          />
          <span className="text-sm text-[var(--foreground)]">
            {t('calendar.recurringLabel')}
          </span>
        </label>
      </form>
    </Modal>
  );
}
