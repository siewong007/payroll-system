import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, CalendarCog, Loader2, Pencil, Plus, Trash2 } from 'lucide-react';
import {
  createLeaveType,
  deleteLeaveType,
  getLeaveTypes,
  updateLeaveType,
} from '@/api/leaveTypes';
import type { LeaveType } from '@/types';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

export function LeaveTypesSection() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();

  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<LeaveType | null>(null);
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [defaultDays, setDefaultDays] = useState('14');
  const [isPaid, setIsPaid] = useState(true);
  const [maxCarryForward, setMaxCarryForward] = useState('0');
  const [carryExpiryMonths, setCarryExpiryMonths] = useState('3');
  const [countMode, setCountMode] = useState<'working_days' | 'calendar_days'>('working_days');
  const [prorateMidYear, setProrateMidYear] = useState(true);
  const [requiresAttachment, setRequiresAttachment] = useState(false);
  const [tenureTiers, setTenureTiers] = useState<{ min_years: number; days: string }[]>([]);
  const [isActive, setIsActive] = useState(true);
  const [formError, setFormError] = useState('');

  const { data: leaveTypes, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['leave-types', { includeInactive: true }],
    queryFn: () => getLeaveTypes(true),
  });

  const resetAndOpenCreate = () => {
    setEditing(null);
    setName('');
    setDescription('');
    setDefaultDays('14');
    setIsPaid(true);
    setMaxCarryForward('0');
    setCarryExpiryMonths('3');
    setCountMode('working_days');
    setProrateMidYear(true);
    setRequiresAttachment(false);
    setTenureTiers([]);
    setIsActive(true);
    setFormError('');
    setModalOpen(true);
  };

  const openEdit = (lt: LeaveType) => {
    setEditing(lt);
    setName(lt.name);
    setDescription(lt.description ?? '');
    setDefaultDays(lt.default_days);
    setIsPaid(lt.is_paid);
    setMaxCarryForward(lt.max_carry_forward);
    setCarryExpiryMonths(String(lt.carry_forward_expiry_months));
    setCountMode(lt.count_mode ?? 'working_days');
    setProrateMidYear(lt.prorate_mid_year ?? true);
    setRequiresAttachment(lt.requires_attachment ?? false);
    setTenureTiers(
      (lt.tenure_tiers ?? []).map((tier) => ({
        min_years: tier.min_years,
        days: String(tier.days),
      })),
    );
    setIsActive(lt.is_active);
    setFormError('');
    setModalOpen(true);
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const expiry = Number(carryExpiryMonths);
      const cleanTiers = tenureTiers
        .map((tier) => ({
          min_years: Math.max(0, Math.round(Number(tier.min_years) || 0)),
          days: tier.days.trim(),
        }))
        .filter((tier) => tier.days.length > 0);
      if (editing) {
        return updateLeaveType(editing.id, {
          ...(editing.is_system ? {} : { name: name.trim(), is_active: isActive }),
          description: description.trim() || undefined,
          clear_description: description.trim().length === 0,
          default_days: defaultDays.trim(),
          is_paid: isPaid,
          max_carry_forward: maxCarryForward.trim(),
          carry_forward_expiry_months: Number.isFinite(expiry) ? expiry : 3,
          count_mode: countMode,
          prorate_mid_year: prorateMidYear,
          requires_attachment: requiresAttachment,
          ...(cleanTiers.length > 0 ? { tenure_tiers: cleanTiers } : { clear_tenure_tiers: true }),
        });
      }
      return createLeaveType({
        name: name.trim(),
        description: description.trim() || undefined,
        default_days: defaultDays.trim(),
        is_paid: isPaid,
        max_carry_forward: maxCarryForward.trim(),
        carry_forward_expiry_months: Number.isFinite(expiry) ? expiry : 3,
        count_mode: countMode,
        prorate_mid_year: prorateMidYear,
        requires_attachment: requiresAttachment,
        ...(cleanTiers.length > 0 ? { tenure_tiers: cleanTiers } : {}),
      });
    },
    onSuccess: async () => {
      setModalOpen(false);
      await queryClient.invalidateQueries({ queryKey: ['leave-types'] });
      toast.success(t('settings.leaveTypes.saved'));
    },
    onError: (err) => {
      const msg = getErrorMessage(err, t('settings.leaveTypes.saveFailed'));
      setFormError(msg);
      toast.error(msg);
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteLeaveType(id),
    onSuccess: async (res) => {
      await queryClient.invalidateQueries({ queryKey: ['leave-types'] });
      toast.success(
        res.deactivated
          ? t('settings.leaveTypes.deactivated')
          : t('settings.leaveTypes.deleted'),
      );
    },
    onError: (err) => toast.error(getErrorMessage(err, t('settings.leaveTypes.deleteFailed'))),
  });

  const handleDelete = async (lt: LeaveType) => {
    const ok = await confirm({
      title: t('settings.leaveTypes.deleteTitle'),
      description: t('settings.leaveTypes.deleteConfirm', { name: lt.name }),
      confirmLabel: t('common.delete'),
      variant: 'danger',
    });
    if (ok) deleteMutation.mutate(lt.id);
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
        <div>
          <h2 className="section-title">{t('settings.sections.leave_types.label')}</h2>
          <p className="text-sm text-gray-600 dark:text-slate-300 mt-1">
            {t('settings.sections.leave_types.description')}
          </p>
        </div>
        <button type="button" onClick={resetAndOpenCreate} className="btn-primary shrink-0">
          <Plus className="w-4 h-4" aria-hidden="true" />
          {t('settings.leaveTypes.add')}
        </button>
      </div>

      {isLoading ? (
        <div role="status" aria-label={t('common.loading')} className="card space-y-3">
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
        </div>
      ) : isError ? (
        <div className="card">
          <EmptyState
            compact
            icon={AlertTriangle}
            title={t('settings.leaveTypes.loadFailed')}
            description={getErrorMessage(error, t('common.error'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : !leaveTypes?.length ? (
        <div className="card">
          <EmptyState
            compact
            icon={CalendarCog}
            title={t('settings.leaveTypes.emptyTitle')}
            description={t('settings.leaveTypes.emptyDescription')}
          />
        </div>
      ) : (
        <div className="card overflow-x-auto !p-0">
          <table className="data-table min-w-full">
            <thead>
              <tr>
                <th className="text-left">{t('settings.leaveTypes.cols.name')}</th>
                <th className="text-right">{t('settings.leaveTypes.cols.defaultDays')}</th>
                <th className="text-left">{t('settings.leaveTypes.cols.paid')}</th>
                <th className="text-right">{t('settings.leaveTypes.cols.carryForward')}</th>
                <th className="text-left">{t('common.status')}</th>
                <th className="text-right">{t('common.actions')}</th>
              </tr>
            </thead>
            <tbody>
              {leaveTypes.map((lt) => (
                <tr key={lt.id}>
                  <td>
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-[var(--foreground)]">{lt.name}</span>
                      {lt.is_system && (
                        <span className="badge-neutral">
                          {t('settings.leaveTypes.systemBadge')}
                        </span>
                      )}
                    </div>
                    {lt.description && (
                      <p className="text-xs text-[var(--muted-foreground)] mt-0.5">{lt.description}</p>
                    )}
                  </td>
                  <td className="text-right tabular-nums text-[var(--foreground)]">
                    {lt.default_days}
                  </td>
                  <td className="text-xs">
                    {lt.is_paid ? t('settings.leaveTypes.paidYes') : t('settings.leaveTypes.paidNo')}
                  </td>
                  <td className="text-right text-xs tabular-nums text-[var(--foreground)]">
                    {lt.max_carry_forward} ({t('settings.leaveTypes.monthsShort', { count: lt.carry_forward_expiry_months })})
                  </td>
                  <td>
                    <span className={lt.is_active ? 'badge-success' : 'badge-neutral'}>
                      {lt.is_active ? t('common.active') : t('common.inactive')}
                    </span>
                  </td>
                  <td className="text-right whitespace-nowrap">
                    <div className="inline-flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => openEdit(lt)}
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                      >
                        <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('common.edit')}
                      </button>
                      {!lt.is_system && (
                        <button
                          type="button"
                          onClick={() => void handleDelete(lt)}
                          disabled={deleteMutation.isPending}
                          className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400"
                        >
                          <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                          {t('common.delete')}
                        </button>
                      )}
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
        title={editing ? t('settings.leaveTypes.editTitle') : t('settings.leaveTypes.createTitle')}
        maxWidth="max-w-lg"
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

          <FormField
            label={t('settings.leaveTypes.fields.name')}
            hint={editing?.is_system ? t('settings.leaveTypes.systemRenameLocked') : undefined}
            required
          >
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                disabled={Boolean(editing?.is_system)}
                className="form-input"
                required
              />
            )}
          </FormField>

          <FormField label={t('settings.leaveTypes.fields.description')}>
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

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <FormField label={t('settings.leaveTypes.fields.defaultDays')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  step="0.5"
                  min="0"
                  max="365"
                  value={defaultDays}
                  onChange={(e) => setDefaultDays(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
            <FormField label={t('settings.leaveTypes.fields.maxCarryForward')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  step="0.5"
                  min="0"
                  max="365"
                  value={maxCarryForward}
                  onChange={(e) => setMaxCarryForward(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('settings.leaveTypes.fields.expiryMonths')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min="0"
                  max="24"
                  value={carryExpiryMonths}
                  onChange={(e) => setCarryExpiryMonths(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('settings.leaveTypes.fields.countMode')}>
              {(aria) => (
                <select
                  {...aria}
                  value={countMode}
                  onChange={(e) =>
                    setCountMode(e.target.value as 'working_days' | 'calendar_days')
                  }
                  className="form-input"
                >
                  <option value="working_days">
                    {t('settings.leaveTypes.countModes.working_days')}
                  </option>
                  <option value="calendar_days">
                    {t('settings.leaveTypes.countModes.calendar_days')}
                  </option>
                </select>
              )}
            </FormField>
            <div className="flex flex-col justify-end gap-2 pb-1">
              <label className="flex items-center gap-2 text-sm text-gray-800 dark:text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={prorateMidYear}
                  onChange={(e) => setProrateMidYear(e.target.checked)}
                  className="rounded border-gray-300 dark:border-slate-600"
                />
                {t('settings.leaveTypes.fields.prorateMidYear')}
              </label>
              <label className="flex items-center gap-2 text-sm text-gray-800 dark:text-slate-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={requiresAttachment}
                  onChange={(e) => setRequiresAttachment(e.target.checked)}
                  className="rounded border-gray-300 dark:border-slate-600"
                />
                {t('settings.leaveTypes.fields.requiresAttachment')}
              </label>
            </div>
          </div>

          <div className="surface-panel p-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <p className="text-xs font-semibold text-[var(--foreground)]">
                  {t('settings.leaveTypes.fields.tenureTiers')}
                </p>
                <p className="text-[11px] text-[var(--muted-foreground)]">
                  {t('settings.leaveTypes.fields.tenureTiersHint')}
                </p>
              </div>
              <div className="flex flex-wrap gap-1.5">
                <button
                  type="button"
                  onClick={() => {
                    const lower = name.toLowerCase();
                    if (lower.includes('sick') || lower.includes('medical')) {
                      setTenureTiers([
                        { min_years: 0, days: '14' },
                        { min_years: 2, days: '18' },
                        { min_years: 5, days: '22' },
                      ]);
                    } else {
                      setTenureTiers([
                        { min_years: 0, days: '8' },
                        { min_years: 2, days: '12' },
                        { min_years: 5, days: '16' },
                      ]);
                    }
                  }}
                  className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                >
                  {t('settings.leaveTypes.ea1955Preset')}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    setTenureTiers((prev) => [
                      ...prev,
                      {
                        min_years: prev.length === 0 ? 0 : (prev[prev.length - 1]?.min_years ?? 0) + 2,
                        days: defaultDays || '14',
                      },
                    ])
                  }
                  className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                >
                  <Plus className="w-3.5 h-3.5" aria-hidden="true" />
                  {t('settings.leaveTypes.addTier')}
                </button>
              </div>
            </div>
            {tenureTiers.length > 0 && (
              <div className="space-y-1.5">
                {tenureTiers.map((tier, idx) => (
                  <div key={idx} className="grid grid-cols-[1fr_1fr_auto] items-center gap-2">
                    <label className="flex items-center gap-1.5 text-xs text-[var(--muted-foreground)]">
                      <span className="shrink-0">{t('settings.leaveTypes.tierMinYears')}</span>
                      <input
                        type="number"
                        min="0"
                        max="60"
                        value={tier.min_years}
                        onChange={(e) => {
                          const v = Number(e.target.value);
                          setTenureTiers((prev) =>
                            prev.map((row, i) =>
                              i === idx ? { ...row, min_years: Number.isFinite(v) ? v : 0 } : row,
                            ),
                          );
                        }}
                        className="form-input text-xs tabular-nums"
                      />
                    </label>
                    <label className="flex items-center gap-1.5 text-xs text-[var(--muted-foreground)]">
                      <span className="shrink-0">{t('settings.leaveTypes.tierDays')}</span>
                      <input
                        type="number"
                        step="0.5"
                        min="0"
                        max="365"
                        value={tier.days}
                        onChange={(e) => {
                          const v = e.target.value;
                          setTenureTiers((prev) =>
                            prev.map((row, i) => (i === idx ? { ...row, days: v } : row)),
                          );
                        }}
                        className="form-input text-xs tabular-nums"
                      />
                    </label>
                    <button
                      type="button"
                      onClick={() => setTenureTiers((prev) => prev.filter((_, i) => i !== idx))}
                      aria-label={t('common.delete')}
                      className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-lg text-[var(--muted-foreground)] hover:text-red-600 dark:hover:text-red-400 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="flex flex-wrap gap-6">
            <label className="flex items-center gap-2 text-sm text-[var(--foreground)] cursor-pointer">
              <input
                type="checkbox"
                checked={isPaid}
                onChange={(e) => setIsPaid(e.target.checked)}
                className="rounded border-[var(--border-strong)] accent-[var(--accent-1)]"
              />
              {t('settings.leaveTypes.fields.isPaid')}
            </label>

            {editing && !editing.is_system && (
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
          </div>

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
