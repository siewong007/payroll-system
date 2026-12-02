import { useState } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Modal } from '@/components/ui/Modal';
import {
  getEmployeeShifts,
  hhmm,
  isOvernight,
  saveEmployeeShifts,
  type CellChoice,
  type ShiftTemplate,
} from '@/api/shifts';
import { useToast } from '@/lib/toast';
import { formatDateWeekday } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';
import { datesThroughSunday, saveBody } from './shiftDraft';

type Scope = 'day' | 'week' | 'everyone';

export function ShiftCellMenu({
  employeeId,
  employeeName,
  date,
  staff,
  templates,
  onClose,
  onEditWeek,
}: {
  employeeId: string;
  employeeName: string;
  date: string;
  staff: { employee_id: string; full_name: string }[];
  templates: ShiftTemplate[];
  onClose: () => void;
  onEditWeek: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [scope, setScope] = useState<Scope>('day');
  const save = useMutation({
    mutationFn: async (choice: CellChoice) => {
      const dates = scope === 'week' ? datesThroughSunday(date) : [date];
      const weekdays = dates.map((day) => new Date(`${day}T00:00:00Z`).getUTCDay());
      const people =
        scope === 'everyone' ? staff : [{ employee_id: employeeId, full_name: employeeName }];
      for (const person of people) {
        const detail = await getEmployeeShifts(person.employee_id);
        await saveEmployeeShifts(person.employee_id, saveBody(detail, dates[0], weekdays, choice));
      }
    },
    onSuccess: () => {
      toast.success(t('attendance.shifts.editor.saved'));
      onClose();
    },
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      await queryClient.invalidateQueries({ queryKey: ['employee-shifts'] });
    },
    onError: (error) =>
      toast.error(getErrorMessage(error, t('attendance.shifts.editor.saveFailed'))),
  });

  const choices: { choice: CellChoice; label: string }[] = [
    ...templates.map((template) => {
      const range = `${hhmm(template.start_time)}–${hhmm(template.end_time)}`;
      const hours = isOvernight(template.start_time, template.end_time)
        ? `${range} (${t('attendance.shifts.nextDay')})`
        : range;
      return { choice: { mode: 'work' as const, template }, label: `${template.name} · ${hours}` };
    }),
    { choice: { mode: 'open' }, label: t('attendance.shifts.rosterImport.flexi') },
    { choice: { mode: 'off' }, label: t('attendance.shifts.modeOff') },
    { choice: { mode: 'default' }, label: t('attendance.shifts.modeDefault') },
  ];
  const scopes: { id: Scope; label: string }[] = [
    { id: 'day', label: t('attendance.shifts.cell.thisDay') },
    { id: 'week', label: t('attendance.shifts.cell.restOfWeek') },
    { id: 'everyone', label: t('attendance.shifts.cell.everyone', { count: staff.length }) },
  ];

  return (
    <Modal
      open
      onClose={() => {
        if (!save.isPending) onClose();
      }}
      title={t('attendance.shifts.cell.title', {
        name: employeeName,
        date: formatDateWeekday(date),
      })}
      maxWidth="max-w-md"
    >
      <div className="space-y-4" aria-busy={save.isPending}>
        <p className="text-sm">{t('attendance.shifts.cell.repeats')}</p>
        <fieldset className="space-y-2">
          <legend className="text-sm font-medium">{t('attendance.shifts.cell.applyTo')}</legend>
          {scopes.map((item) => (
            <label key={item.id} className="flex min-h-11 items-center gap-2 text-sm">
              <input
                type="radio"
                name="shift-cell-scope"
                checked={scope === item.id}
                disabled={save.isPending}
                onChange={() => setScope(item.id)}
              />
              {item.label}
            </label>
          ))}
        </fieldset>
        <div className="grid gap-2">
          {choices.map((item) => (
            <button
              key={item.choice.mode === 'work' ? item.choice.template.id : item.choice.mode}
              type="button"
              className="btn-secondary min-h-11 justify-start text-start"
              disabled={save.isPending}
              onClick={() => save.mutate(item.choice)}
            >
              {item.label}
            </button>
          ))}
        </div>
        {save.isError && (
          <p role="alert" className="text-sm text-red-700 dark:text-red-300">
            {getErrorMessage(save.error, t('attendance.shifts.editor.saveFailed'))}
          </p>
        )}
        <button
          type="button"
          className="btn-secondary min-h-11"
          disabled={save.isPending}
          onClick={onEditWeek}
        >
          {t('attendance.shifts.cell.editWeek')}
        </button>
      </div>
    </Modal>
  );
}
