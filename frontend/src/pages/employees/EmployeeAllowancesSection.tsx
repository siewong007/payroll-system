import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Coins, Pencil, Plus, Trash2 } from 'lucide-react';
import {
  createEmployeeAllowance,
  deleteEmployeeAllowance,
  listEmployeeAllowances,
  updateEmployeeAllowance,
} from '@/api/employees';
import { getPayComponents } from '@/api/payComponents';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { useConfirm } from '@/lib/confirm';
import { formatDate } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage, parseRmToSen, todayLocalDate } from '@/lib/utils';
import type {
  CreateEmployeeAllowanceRequest,
  EmployeeAllowance,
  UpdateEmployeeAllowanceRequest,
} from '@/types';

export function EmployeeAllowancesSection({
  employeeId,
  canEdit,
}: {
  employeeId: string;
  canEdit: boolean;
}) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const toast = useToast();
  const queryClient = useQueryClient();

  const [editing, setEditing] = useState<EmployeeAllowance | null>(null);
  const [showModal, setShowModal] = useState(false);
  const [payComponentId, setPayComponentId] = useState('');
  const [name, setName] = useState('');
  const [allowanceType, setAllowanceType] = useState('fixed_allowance');
  const [amountRm, setAmountRm] = useState('');
  const [isTaxable, setIsTaxable] = useState(true);
  const [isRecurring, setIsRecurring] = useState(true);
  const [effectiveFrom, setEffectiveFrom] = useState(() => todayLocalDate());
  const [effectiveTo, setEffectiveTo] = useState('');
  const [description, setDescription] = useState('');

  const allowancesQuery = useQuery({
    queryKey: ['employeeAllowances', employeeId],
    queryFn: () => listEmployeeAllowances(employeeId),
  });

  const payComponentsQuery = useQuery({
    queryKey: ['payComponents'],
    queryFn: () => getPayComponents(),
    enabled: canEdit,
  });

  const earningComponents = (payComponentsQuery.data ?? []).filter(
    (c) => c.category === 'earning' && c.is_active,
  );

  const openCreate = () => {
    setEditing(null);
    setPayComponentId('');
    setName('');
    setAllowanceType('fixed_allowance');
    setAmountRm('');
    setIsTaxable(true);
    setIsRecurring(true);
    setEffectiveFrom(todayLocalDate());
    setEffectiveTo('');
    setDescription('');
    setShowModal(true);
  };

  const openEdit = (item: EmployeeAllowance) => {
    setEditing(item);
    setPayComponentId(item.pay_component_id ?? '');
    setName(item.name);
    setAllowanceType(item.allowance_type || 'fixed_allowance');
    setAmountRm((item.amount / 100).toFixed(2));
    setIsTaxable(item.is_taxable ?? true);
    setIsRecurring(item.is_recurring ?? true);
    setEffectiveFrom(item.effective_from);
    setEffectiveTo(item.effective_to ?? '');
    setDescription(item.description ?? '');
    setShowModal(true);
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const amountSen = parseRmToSen(amountRm);
      if (amountSen === null || amountSen <= 0) {
        throw new Error(t('employees.allowances.invalidAmount'));
      }
      if (!effectiveFrom) {
        throw new Error(t('employees.allowances.effectiveFromRequired'));
      }
      if (!payComponentId && !name.trim()) {
        throw new Error(t('employees.allowances.nameOrComponentRequired'));
      }

      if (editing) {
        const req: UpdateEmployeeAllowanceRequest = {
          ...(payComponentId
            ? { pay_component_id: payComponentId }
            : editing.pay_component_id
              ? { clear_pay_component_id: true }
              : {}),
          name: name.trim() || undefined,
          allowance_type: allowanceType.trim() || undefined,
          amount: amountSen,
          is_taxable: isTaxable,
          is_recurring: isRecurring,
          effective_from: effectiveFrom,
          ...(effectiveTo
            ? { effective_to: effectiveTo }
            : editing.effective_to
              ? { clear_effective_to: true }
              : {}),
          description: description.trim() || undefined,
        };
        return updateEmployeeAllowance(employeeId, editing.id, req);
      }

      const req: CreateEmployeeAllowanceRequest = {
        pay_component_id: payComponentId || undefined,
        name: name.trim() || undefined,
        allowance_type: allowanceType.trim() || undefined,
        amount: amountSen,
        is_taxable: isTaxable,
        is_recurring: isRecurring,
        effective_from: effectiveFrom,
        effective_to: effectiveTo || undefined,
        description: description.trim() || undefined,
      };
      return createEmployeeAllowance(employeeId, req);
    },
    onSuccess: async () => {
      toast.success(t('employees.allowances.saved'));
      setShowModal(false);
      await queryClient.invalidateQueries({ queryKey: ['employeeAllowances', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.allowances.saveFailed'))),
  });

  const deleteMutation = useMutation({
    mutationFn: (allowanceId: string) => deleteEmployeeAllowance(employeeId, allowanceId),
    onSuccess: async () => {
      toast.success(t('employees.allowances.deleted'));
      await queryClient.invalidateQueries({ queryKey: ['employeeAllowances', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.allowances.deleteFailed'))),
  });

  const items = allowancesQuery.data ?? [];

  return (
    <section className="card space-y-4">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <h2 className="text-lg font-semibold text-gray-900 dark:text-slate-100 flex items-center gap-2">
          <Coins className="w-4 h-4" aria-hidden="true" />
          {t('employees.allowances.title')}
        </h2>
        {canEdit && (
          <button
            type="button"
            onClick={openCreate}
            className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs self-start sm:self-auto"
          >
            <Plus className="w-3.5 h-3.5" aria-hidden="true" />
            {t('employees.allowances.add')}
          </button>
        )}
      </div>

      {allowancesQuery.isError ? (
        <p className="text-sm text-red-600 dark:text-red-400">
          {getErrorMessage(allowancesQuery.error, t('employees.allowances.loadFailed'))}
        </p>
      ) : items.length === 0 ? (
        <p className="text-sm text-gray-500 dark:text-slate-400">
          {t('employees.allowances.empty')}
        </p>
      ) : (
        <div className="divide-y divide-gray-100 dark:divide-slate-800">
          {items.map((item) => (
            <div key={item.id} className="py-2.5 flex flex-wrap items-center justify-between gap-3 text-sm">
              <div className="min-w-0 space-y-0.5">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium text-gray-900 dark:text-slate-100">{item.name}</span>
                  <span className="px-2 py-0.5 rounded-full text-[11px] font-medium bg-gray-100 text-gray-700 dark:bg-slate-800 dark:text-slate-300">
                    {item.is_taxable !== false
                      ? t('employees.allowances.taxable')
                      : t('employees.allowances.nonTaxable')}
                  </span>
                  {item.is_recurring === false && (
                    <span className="px-2 py-0.5 rounded-full text-[11px] font-medium bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300">
                      {t('employees.allowances.oneTime')}
                    </span>
                  )}
                </div>
                <div className="text-xs text-gray-500 dark:text-slate-400">
                  {t('employees.allowances.effectiveWindow', {
                    from: formatDate(item.effective_from),
                    to: item.effective_to ? formatDate(item.effective_to) : t('employees.allowances.ongoing'),
                  })}
                  {item.description ? ` · ${item.description}` : ''}
                </div>
              </div>
              <div className="flex items-center gap-2">
                <span className="font-semibold tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                  {formatMYR(item.amount)}
                </span>
                {canEdit && (
                  <>
                    <button
                      type="button"
                      onClick={() => openEdit(item)}
                      aria-label={t('common.edit')}
                      className="btn-secondary min-h-8 !py-1 !px-2 !text-xs"
                    >
                      <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      disabled={deleteMutation.isPending}
                      onClick={async () => {
                        const ok = await confirm({
                          title: t('employees.allowances.deleteTitle'),
                          description: t('employees.allowances.deleteConfirm', { name: item.name }),
                          confirmLabel: t('common.delete'),
                          variant: 'danger',
                        });
                        if (ok) deleteMutation.mutate(item.id);
                      }}
                      aria-label={t('common.delete')}
                      className="btn-secondary min-h-8 !py-1 !px-2 !text-xs text-red-600 dark:text-red-400"
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </>
                )}
              </div>
            </div>
          ))}
        </div>
      )}

      <Modal
        open={showModal}
        onClose={() => setShowModal(false)}
        title={editing ? t('employees.allowances.editTitle') : t('employees.allowances.add')}
        footer={
          <div className="flex justify-end gap-2">
            <button type="button" onClick={() => setShowModal(false)} className="btn-secondary min-h-10">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={saveMutation.isPending}
              onClick={() => saveMutation.mutate()}
              className="btn-primary min-h-10 disabled:opacity-50"
            >
              {t('common.save')}
            </button>
          </div>
        }
      >
        <div className="space-y-4">
          <FormField label={t('employees.allowances.payComponent')}>
            {(aria) => (
              <select
                {...aria}
                value={payComponentId}
                onChange={(e) => {
                  const id = e.target.value;
                  setPayComponentId(id);
                  const comp = earningComponents.find((c) => c.id === id);
                  if (comp) {
                    if (!name.trim()) setName(comp.name);
                    setAllowanceType(comp.item_type || 'fixed_allowance');
                    setIsTaxable(comp.subject_to_pcb);
                  }
                }}
                className="form-input"
              >
                <option value="">{t('employees.allowances.customComponent')}</option>
                {earningComponents.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.code} · {c.name}
                  </option>
                ))}
              </select>
            )}
          </FormField>

          <FormField label={t('employees.allowances.name')} required={!payComponentId}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="form-input"
                placeholder={t('employees.allowances.namePlaceholder')}
              />
            )}
          </FormField>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('payroll.process.amountRm')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="decimal"
                  value={amountRm}
                  onChange={(e) => setAmountRm(e.target.value)}
                  placeholder="0.00"
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.allowances.type')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={allowanceType}
                  onChange={(e) => setAllowanceType(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('employees.allowances.effectiveFrom')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={effectiveFrom}
                  onChange={(e) => setEffectiveFrom(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('employees.allowances.effectiveTo')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={effectiveTo}
                  onChange={(e) => setEffectiveTo(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>

          <div className="flex flex-wrap gap-6 pt-1">
            <label className="flex items-center gap-2 cursor-pointer text-sm text-gray-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={isTaxable}
                onChange={(e) => setIsTaxable(e.target.checked)}
                className="w-4 h-4 rounded border-gray-300 dark:border-slate-700 accent-[var(--accent-1)]"
              />
              {t('employees.allowances.taxable')}
            </label>
            <label className="flex items-center gap-2 cursor-pointer text-sm text-gray-700 dark:text-slate-200">
              <input
                type="checkbox"
                checked={isRecurring}
                onChange={(e) => setIsRecurring(e.target.checked)}
                className="w-4 h-4 rounded border-gray-300 dark:border-slate-700 accent-[var(--accent-1)]"
              />
              {t('employees.allowances.recurring')}
            </label>
          </div>

          <FormField label={t('payroll.process.description')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>
        </div>
      </Modal>
    </section>
  );
}
