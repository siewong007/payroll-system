import { useState } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Modal } from '@/components/ui/Modal';
import {
  getEmployeeShifts,
  hhmm,
  isOvernight,
  saveEmployeeShifts,
  setDatedShifts,
  setShiftOffDays,
  type CellChoice,
  type ShiftDayMode,
  type ShiftTemplate,
} from '@/api/shifts';
import { useToast } from '@/lib/toast';
import { formatDateMedium, formatDateWeekday } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';
import { datesThroughSunday, saveBody } from './shiftDraft';

type Scope = 'day' | 'date_only' | 'week' | 'everyone';

export function ShiftCellMenu({
  employeeId,
  employeeName,
  date,
  mode,
  offOnce,
  staff,
  templates,
  onClose,
  onEditWeek,
}: {
  employeeId: string;
  employeeName: string;
  date: string;
  mode: ShiftDayMode;
  offOnce: boolean;
  staff: { employee_id: string; full_name: string }[];
  templates: ShiftTemplate[];
  onClose: () => void;
  onEditWeek: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [scope, setScope] = useState<Scope>('day');
  const [everyoneOff, setEveryoneOff] = useState(false);
  const saveOff = useMutation({
    mutationFn: (off: boolean) => {
      const shown = staff.map((person) => person.employee_id);
      const employee_ids =
        everyoneOff && shown.length > 1 ? [...new Set([employeeId, ...shown])] : [employeeId];
      return setShiftOffDays({ date, employee_ids, off });
    },
    onSuccess: (_result, off) => {
      toast.success(
        t(off ? 'attendance.shifts.cell.offOnceSaved' : 'attendance.shifts.cell.offOnceCleared'),
      );
      onClose();
    },
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      await queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      await queryClient.invalidateQueries({ queryKey: ['employee-shifts'] });
    },
    onError: (error) =>
      toast.error(getErrorMessage(error, t('attendance.shifts.cell.offOnceFailed'))),
  });
  const save = useMutation({
    mutationFn: async (choice: CellChoice) => {
      if (scope === 'date_only' || scope === 'everyone') {
        const employee_ids =
          scope === 'everyone'
            ? [...new Set([employeeId, ...staff.map((person) => person.employee_id)])]
            : [employeeId];
        if (choice.mode === 'template') {
          const tpl = choice.template;
          return setDatedShifts({
            date,
            employee_ids,
            mode: tpl.is_open ? 'open' : 'work',
            shift_template_id: tpl.id,
            ...(tpl.is_open
              ? {}
              : {
                  start_time: hhmm(tpl.start_time),
                  end_time: hhmm(tpl.end_time),
                  grace_minutes: tpl.grace_minutes,
                }),
          });
        }
        return setDatedShifts({
          date,
          employee_ids,
          mode: choice.mode,
        });
      }
      const dates = scope === 'week' ? datesThroughSunday(date) : [date];
      const weekdays = dates.map((day) => new Date(`${day}T00:00:00Z`).getUTCDay());
      const detail = await getEmployeeShifts(employeeId);
      return saveEmployeeShifts(employeeId, saveBody(detail, dates[0], weekdays, choice));
    },
    onSuccess: () => {
      toast.success(t('attendance.shifts.editor.saved'));
      onClose();
    },
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: ['shift-overview'] });
      await queryClient.invalidateQueries({ queryKey: ['shift-week-roster'] });
      await queryClient.invalidateQueries({ queryKey: ['employee-shifts'] });
    },
    onError: (error) =>
      toast.error(getErrorMessage(error, t('attendance.shifts.editor.saveFailed'))),
  });

  const choices: { choice: CellChoice; label: string }[] = [
    ...templates.map((template) => {
      if (template.is_open)
        return {
          choice: { mode: 'template' as const, template },
          label: `${template.name} · ${t('attendance.shifts.modeOpen')}`,
        };
      const range = `${hhmm(template.start_time)}–${hhmm(template.end_time)}`;
      const hours = isOvernight(template.start_time, template.end_time)
        ? `${range} (${t('attendance.shifts.nextDay')})`
        : range;
      return {
        choice: { mode: 'template' as const, template },
        label: `${template.name} · ${hours}`,
      };
    }),
    { choice: { mode: 'open' }, label: t('attendance.shifts.rosterImport.flexi') },
    { choice: { mode: 'off' }, label: t('attendance.shifts.modeOff') },
    { choice: { mode: 'default' }, label: t('attendance.shifts.modeDefault') },
  ];
  const scopes: { id: Scope; label: string }[] = [
    { id: 'day', label: t('attendance.shifts.cell.thisDay') },
    { id: 'date_only', label: t('attendance.shifts.cell.thisDateOnly') },
    { id: 'week', label: t('attendance.shifts.cell.restOfWeek') },
    { id: 'everyone', label: t('attendance.shifts.cell.everyone', { count: staff.length }) },
  ];

  return (
    <Modal
      open
      onClose={() => {
        if (!save.isPending && !saveOff.isPending) onClose();
      }}
      title={t('attendance.shifts.cell.title', {
        name: employeeName,
        date: formatDateWeekday(date),
      })}
      maxWidth="max-w-md"
    >
      <div className="space-y-4" aria-busy={save.isPending || saveOff.isPending}>
        {offOnce ? (
          <div className="space-y-2 rounded-lg border border-amber-200 bg-amber-50 p-3 dark:border-amber-500/30 dark:bg-amber-500/10">
            <p className="text-sm">{t('attendance.shifts.cell.offOnceCurrent')}</p>
            {staff.length > 1 && (
              <label className="flex min-h-11 items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={everyoneOff}
                  disabled={saveOff.isPending}
                  onChange={(event) => setEveryoneOff(event.target.checked)}
                />
                {t('attendance.shifts.cell.offOnceEveryone', { count: staff.length })}
              </label>
            )}
            <button
              type="button"
              className="btn-primary min-h-11 w-full"
              disabled={save.isPending || saveOff.isPending}
              onClick={() => saveOff.mutate(false)}
            >
              {t('attendance.shifts.cell.backOnShift')}
            </button>
          </div>
        ) : (
          mode !== 'off' && (
            <div className="space-y-2 rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
              <p className="text-sm text-[var(--muted-foreground)]">
                {t('attendance.shifts.cell.offOnceHint')}
              </p>
              {staff.length > 1 && (
                <label className="flex min-h-11 items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={everyoneOff}
                    disabled={saveOff.isPending}
                    onChange={(event) => setEveryoneOff(event.target.checked)}
                  />
                  {t('attendance.shifts.cell.offOnceEveryone', { count: staff.length })}
                </label>
              )}
              <button
                type="button"
                className="btn-primary min-h-11 w-full"
                disabled={save.isPending || saveOff.isPending}
                onClick={() => saveOff.mutate(true)}
              >
                {t('attendance.shifts.cell.offOnceAction', { date: formatDateMedium(date) })}
              </button>
            </div>
          )
        )}
        {saveOff.isError && (
          <p role="alert" className="text-sm text-red-700 dark:text-red-300">
            {getErrorMessage(saveOff.error, t('attendance.shifts.cell.offOnceFailed'))}
          </p>
        )}
        <p className="text-sm">{t('attendance.shifts.cell.repeats')}</p>
        <fieldset className="space-y-2">
          <legend className="text-sm font-medium">{t('attendance.shifts.cell.applyTo')}</legend>
          {scopes.map((item) => (
            <label key={item.id} className="flex min-h-11 items-center gap-2 text-sm">
              <input
                type="radio"
                name="shift-cell-scope"
                checked={scope === item.id}
                disabled={save.isPending || saveOff.isPending}
                onChange={() => setScope(item.id)}
              />
              {item.label}
            </label>
          ))}
        </fieldset>
        <div className="grid gap-2">
          {choices.map((item) => (
            <button
              key={item.choice.mode === 'template' ? item.choice.template.id : item.choice.mode}
              type="button"
              className="btn-secondary min-h-11 justify-start text-start"
              disabled={save.isPending || saveOff.isPending}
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
          className="btn-secondary min-h-11 w-full"
          disabled={save.isPending || saveOff.isPending}
          onClick={onEditWeek}
        >
          {t('attendance.shifts.cell.editWeek')}
        </button>
      </div>
    </Modal>
  );
}
