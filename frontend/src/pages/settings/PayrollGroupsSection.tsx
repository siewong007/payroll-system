import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Layers, Loader2, Pencil, Plus, Trash2 } from 'lucide-react';
import {
  createPayrollGroup,
  deletePayrollGroup,
  listPayrollGroups,
  updatePayrollGroup,
} from '@/api/payroll';
import type { PayrollGroup } from '@/types';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

export function PayrollGroupsSection() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();

  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<PayrollGroup | null>(null);
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [cutoffDay, setCutoffDay] = useState('25');
  const [paymentDay, setPaymentDay] = useState('28');
  const [isActive, setIsActive] = useState(true);
  const [formError, setFormError] = useState('');

  const { data: groups, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['payroll-groups', { includeInactive: true }],
    queryFn: () => listPayrollGroups(true),
  });

  const openCreate = () => {
    setEditing(null);
    setName('');
    setDescription('');
    setCutoffDay('25');
    setPaymentDay('28');
    setIsActive(true);
    setFormError('');
    setModalOpen(true);
  };

  const openEdit = (group: PayrollGroup) => {
    setEditing(group);
    setName(group.name);
    setDescription(group.description ?? '');
    setCutoffDay(String(group.cutoff_day));
    setPaymentDay(String(group.payment_day));
    setIsActive(group.is_active);
    setFormError('');
    setModalOpen(true);
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const cutoff = Number(cutoffDay);
      const payment = Number(paymentDay);
      if (editing) {
        return updatePayrollGroup(editing.id, {
          name: name.trim(),
          description: description.trim() || undefined,
          clear_description: description.trim().length === 0,
          cutoff_day: cutoff,
          payment_day: payment,
          is_active: isActive,
        });
      }
      return createPayrollGroup({
        name: name.trim(),
        description: description.trim() || undefined,
        cutoff_day: cutoff,
        payment_day: payment,
      });
    },
    onSuccess: async () => {
      setModalOpen(false);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ['payroll-groups'] }),
        queryClient.invalidateQueries({ queryKey: ['payrollGroups'] }),
      ]);
      toast.success(t('settings.payrollGroups.saved'));
    },
    onError: (err) => {
      const msg = getErrorMessage(err, t('settings.payrollGroups.saveFailed'));
      setFormError(msg);
      toast.error(msg);
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deletePayrollGroup(id),
    onSuccess: async (res) => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ['payroll-groups'] }),
        queryClient.invalidateQueries({ queryKey: ['payrollGroups'] }),
      ]);
      toast.success(
        res.deactivated
          ? t('settings.payrollGroups.deactivated')
          : t('settings.payrollGroups.deleted'),
      );
    },
    onError: (err) => toast.error(getErrorMessage(err, t('settings.payrollGroups.deleteFailed'))),
  });

  const handleDelete = async (group: PayrollGroup) => {
    const ok = await confirm({
      title: t('settings.payrollGroups.deleteTitle'),
      description: t('settings.payrollGroups.deleteConfirm', { name: group.name }),
      confirmLabel: t('common.delete'),
      variant: 'danger',
    });
    if (ok) deleteMutation.mutate(group.id);
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
        <div>
          <h2 className="section-title">{t('settings.sections.payroll_groups.label')}</h2>
          <p className="text-sm text-gray-600 dark:text-slate-300 mt-1">
            {t('settings.sections.payroll_groups.description')}
          </p>
        </div>
        <button type="button" onClick={openCreate} className="btn-primary shrink-0">
          <Plus className="w-4 h-4" aria-hidden="true" />
          {t('settings.payrollGroups.add')}
        </button>
      </div>

      {isLoading ? (
        <div role="status" aria-label={t('common.loading')} className="card space-y-3">
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
        </div>
      ) : isError ? (
        <div className="card">
          <EmptyState
            compact
            icon={AlertTriangle}
            title={t('settings.payrollGroups.loadFailed')}
            description={getErrorMessage(error, t('common.error'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : !groups?.length ? (
        <div className="card">
          <EmptyState
            compact
            icon={Layers}
            title={t('settings.payrollGroups.emptyTitle')}
            description={t('settings.payrollGroups.emptyDescription')}
          />
        </div>
      ) : (
        <div className="card overflow-x-auto !p-0">
          <table className="data-table min-w-full">
            <thead>
              <tr>
                <th className="text-left">{t('settings.payrollGroups.cols.name')}</th>
                <th className="text-right">{t('settings.payrollGroups.cols.cutoffDay')}</th>
                <th className="text-right">{t('settings.payrollGroups.cols.paymentDay')}</th>
                <th className="text-left">{t('common.status')}</th>
                <th className="text-right">{t('common.actions')}</th>
              </tr>
            </thead>
            <tbody>
              {groups.map((g) => (
                <tr key={g.id}>
                  <td>
                    <p className="font-medium text-[var(--foreground)]">{g.name}</p>
                    {g.description && (
                      <p className="text-xs text-[var(--muted-foreground)] mt-0.5">{g.description}</p>
                    )}
                  </td>
                  <td className="text-right tabular-nums text-[var(--foreground)]">
                    {g.cutoff_day}
                  </td>
                  <td className="text-right tabular-nums text-[var(--foreground)]">
                    {g.payment_day}
                  </td>
                  <td>
                    <span className={g.is_active ? 'badge-success' : 'badge-neutral'}>
                      {g.is_active ? t('common.active') : t('common.inactive')}
                    </span>
                  </td>
                  <td className="text-right whitespace-nowrap">
                    <div className="inline-flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => openEdit(g)}
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                      >
                        <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('common.edit')}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDelete(g)}
                        disabled={deleteMutation.isPending}
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400"
                      >
                        <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('common.delete')}
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <Modal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        title={editing ? t('settings.payrollGroups.editTitle') : t('settings.payrollGroups.createTitle')}
        maxWidth="max-w-md"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setFormError('');
            saveMutation.mutate();
          }}
          className="space-y-4"
        >
          {formError && (
            <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/25">
              {formError}
            </div>
          )}

          <FormField label={t('settings.payrollGroups.fields.name')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="form-input"
                required
              />
            )}
          </FormField>

          <FormField label={t('settings.payrollGroups.fields.description')}>
            {(aria) => (
              <textarea
                {...aria}
                rows={2}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>

          <div className="grid grid-cols-2 gap-3">
            <FormField label={t('settings.payrollGroups.fields.cutoffDay')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min={1}
                  max={31}
                  value={cutoffDay}
                  onChange={(e) => setCutoffDay(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
            <FormField label={t('settings.payrollGroups.fields.paymentDay')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min={1}
                  max={31}
                  value={paymentDay}
                  onChange={(e) => setPaymentDay(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
          </div>

          {editing && (
            <label className="flex items-center gap-2 text-sm text-[var(--foreground)] cursor-pointer">
              <input
                type="checkbox"
                checked={isActive}
                onChange={(e) => setIsActive(e.target.checked)}
                className="rounded border-[var(--border-strong)] accent-[var(--accent-1)]"
              />
              {t('common.active')}
            </label>
          )}

          <div className="flex flex-col-reverse sm:flex-row justify-end gap-2 pt-2">
            <button type="button" onClick={() => setModalOpen(false)} className="btn-secondary w-full sm:w-auto">
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={saveMutation.isPending || !name.trim()}
              className="btn-primary w-full sm:w-auto inline-flex items-center gap-2"
            >
              {saveMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('common.save')}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
