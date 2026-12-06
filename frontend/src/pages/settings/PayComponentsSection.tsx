import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  Banknote,
  Loader2,
  Pencil,
  Plus,
  Trash2,
} from 'lucide-react';
import {
  createPayComponent,
  deletePayComponent,
  getPayComponents,
  updatePayComponent,
} from '@/api/payComponents';
import type { PayComponent } from '@/types';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';

type CategoryFilter = 'all' | 'earning' | 'deduction';

export function PayComponentsSection() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();

  const [categoryFilter, setCategoryFilter] = useState<CategoryFilter>('all');
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<PayComponent | null>(null);

  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [category, setCategory] = useState<'earning' | 'deduction'>('earning');
  const [itemType, setItemType] = useState('monthly_allowance');
  const [subjectToEpf, setSubjectToEpf] = useState(true);
  const [subjectToSocso, setSubjectToSocso] = useState(true);
  const [subjectToEis, setSubjectToEis] = useState(true);
  const [subjectToPcb, setSubjectToPcb] = useState(true);
  const [subjectToHrdf, setSubjectToHrdf] = useState(true);
  const [taxExemptCapRm, setTaxExemptCapRm] = useState('');
  const [prorationMode, setProrationMode] = useState<'calendar_days' | 'none'>('calendar_days');
  const [eaFormBox, setEaFormBox] = useState('');
  const [glAccountCode, setGlAccountCode] = useState('');
  const [sortOrder, setSortOrder] = useState('100');
  const [isActive, setIsActive] = useState(true);
  const [formError, setFormError] = useState('');

  const {
    data: components,
    isLoading,
    isError,
    error,
    refetch,
  } = useQuery({
    queryKey: ['pay-components', { includeInactive: true }],
    queryFn: () => getPayComponents({ includeInactive: true }),
  });

  const filteredComponents = useMemo(
    () =>
      (components ?? []).filter((c) =>
        categoryFilter === 'all' ? true : c.category === categoryFilter,
      ),
    [components, categoryFilter],
  );

  const openCreate = () => {
    setEditing(null);
    setCode('');
    setName('');
    setDescription('');
    setCategory('earning');
    setItemType('monthly_allowance');
    setSubjectToEpf(true);
    setSubjectToSocso(true);
    setSubjectToEis(true);
    setSubjectToPcb(true);
    setSubjectToHrdf(true);
    setTaxExemptCapRm('');
    setProrationMode('calendar_days');
    setEaFormBox('');
    setGlAccountCode('');
    setSortOrder('100');
    setIsActive(true);
    setFormError('');
    setModalOpen(true);
  };

  const openEdit = (comp: PayComponent) => {
    setEditing(comp);
    setCode(comp.code);
    setName(comp.name);
    setDescription(comp.description ?? '');
    setCategory(comp.category);
    setItemType(comp.item_type);
    setSubjectToEpf(comp.subject_to_epf);
    setSubjectToSocso(comp.subject_to_socso);
    setSubjectToEis(comp.subject_to_eis);
    setSubjectToPcb(comp.subject_to_pcb);
    setSubjectToHrdf(comp.subject_to_hrdf);
    setTaxExemptCapRm(
      comp.tax_exempt_cap_sen != null ? (comp.tax_exempt_cap_sen / 100).toFixed(2) : '',
    );
    setProrationMode(comp.proration_mode);
    setEaFormBox(comp.ea_form_box ?? '');
    setGlAccountCode(comp.gl_account_code ?? '');
    setSortOrder(String(comp.sort_order));
    setIsActive(comp.is_active);
    setFormError('');
    setModalOpen(true);
  };

  const handleCategoryChange = (nextCategory: 'earning' | 'deduction') => {
    setCategory(nextCategory);
    if (nextCategory === 'deduction') {
      setSubjectToEpf(false);
      setSubjectToSocso(false);
      setSubjectToEis(false);
      setSubjectToPcb(false);
      setSubjectToHrdf(false);
      setTaxExemptCapRm('');
      setProrationMode('none');
      if (!editing && (itemType === 'monthly_allowance' || itemType === 'other_earning' || itemType === 'bonus')) {
        setItemType('manual_deduction');
      }
    } else if (!editing && itemType === 'manual_deduction') {
      setItemType('monthly_allowance');
    }
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const parsedSort = Number(sortOrder);
      const sort = Number.isFinite(parsedSort) ? Math.trunc(parsedSort) : 100;
      const capText = taxExemptCapRm.trim();
      let capSen: number | undefined;
      if (category === 'earning' && capText.length > 0) {
        const parsedCap = parseRmToSen(capText);
        if (parsedCap === null) {
          throw new Error(t('settings.payComponents.invalidCap'));
        }
        capSen = parsedCap;
      }

      if (editing) {
        return updatePayComponent(editing.id, {
          ...(editing.is_system
            ? {}
            : {
                code: code.trim(),
                category,
                item_type: itemType.trim(),
              }),
          name: name.trim(),
          description: description.trim() || undefined,
          clear_description: description.trim().length === 0,
          subject_to_epf: category === 'earning' ? subjectToEpf : false,
          subject_to_socso: category === 'earning' ? subjectToSocso : false,
          subject_to_eis: category === 'earning' ? subjectToEis : false,
          subject_to_pcb: category === 'earning' ? subjectToPcb : false,
          subject_to_hrdf: category === 'earning' ? subjectToHrdf : false,
          tax_exempt_cap_sen: capSen,
          clear_tax_exempt_cap: category === 'deduction' || capText.length === 0,
          proration_mode: prorationMode,
          ea_form_box: eaFormBox.trim() || undefined,
          clear_ea_form_box: eaFormBox.trim().length === 0,
          gl_account_code: glAccountCode.trim() || undefined,
          clear_gl_account_code: glAccountCode.trim().length === 0,
          sort_order: sort,
          is_active: isActive,
        });
      }

      return createPayComponent({
        code: code.trim(),
        name: name.trim(),
        description: description.trim() || undefined,
        category,
        item_type: itemType.trim(),
        subject_to_epf: category === 'earning' ? subjectToEpf : false,
        subject_to_socso: category === 'earning' ? subjectToSocso : false,
        subject_to_eis: category === 'earning' ? subjectToEis : false,
        subject_to_pcb: category === 'earning' ? subjectToPcb : false,
        subject_to_hrdf: category === 'earning' ? subjectToHrdf : false,
        tax_exempt_cap_sen: capSen,
        proration_mode: prorationMode,
        ea_form_box: eaFormBox.trim() || undefined,
        gl_account_code: glAccountCode.trim() || undefined,
        sort_order: sort,
      });
    },
    onSuccess: async () => {
      setModalOpen(false);
      await queryClient.invalidateQueries({ queryKey: ['pay-components'] });
      toast.success(t('settings.payComponents.saved'));
    },
    onError: (err) => {
      const msg = getErrorMessage(err, t('settings.payComponents.saveFailed'));
      setFormError(msg);
      toast.error(msg);
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deletePayComponent(id),
    onSuccess: async (res) => {
      await queryClient.invalidateQueries({ queryKey: ['pay-components'] });
      toast.success(
        res.deactivated
          ? t('settings.payComponents.deactivated')
          : t('settings.payComponents.deleted'),
      );
    },
    onError: (err) =>
      toast.error(getErrorMessage(err, t('settings.payComponents.deleteFailed'))),
  });

  const handleDelete = async (comp: PayComponent) => {
    const ok = await confirm({
      title: t('settings.payComponents.deleteTitle'),
      description: t('settings.payComponents.deleteConfirm', { name: comp.name }),
      confirmLabel: t('common.delete'),
      variant: 'danger',
    });
    if (ok) deleteMutation.mutate(comp.id);
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
        <div>
          <h2 className="section-title">{t('settings.sections.pay_components.label')}</h2>
          <p className="text-sm text-gray-600 dark:text-slate-300 mt-1">
            {t('settings.sections.pay_components.description')}
          </p>
        </div>
        <button type="button" onClick={openCreate} className="btn-primary shrink-0">
          <Plus className="w-4 h-4" aria-hidden="true" />
          {t('settings.payComponents.add')}
        </button>
      </div>

      <div className="flex flex-wrap gap-2">
        {(['all', 'earning', 'deduction'] as const).map((filterVal) => {
          const active = categoryFilter === filterVal;
          return (
            <button
              key={filterVal}
              type="button"
              onClick={() => setCategoryFilter(filterVal)}
              className={`rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${
                active
                  ? 'bg-[var(--accent-1)] text-white'
                  : 'bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300 hover:bg-gray-200 dark:hover:bg-slate-700'
              }`}
            >
              {t(`settings.payComponents.filters.${filterVal}`)}
            </button>
          );
        })}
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
            title={t('settings.payComponents.loadFailed')}
            description={getErrorMessage(error, t('common.error'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : filteredComponents.length === 0 ? (
        <div className="card">
          <EmptyState
            compact
            icon={Banknote}
            title={t('settings.payComponents.emptyTitle')}
            description={t('settings.payComponents.emptyDescription')}
          />
        </div>
      ) : (
        <div className="card overflow-x-auto !p-0">
          <table className="min-w-full divide-y divide-gray-100 dark:divide-slate-800 text-sm">
            <thead className="bg-gray-50/80 dark:bg-slate-800/60 text-xs uppercase text-gray-500 dark:text-slate-400">
              <tr>
                <th className="px-4 py-3 text-left font-semibold">{t('settings.payComponents.cols.component')}</th>
                <th className="px-4 py-3 text-left font-semibold">{t('settings.payComponents.cols.category')}</th>
                <th className="px-4 py-3 text-left font-semibold">{t('settings.payComponents.cols.statutory')}</th>
                <th className="px-4 py-3 text-left font-semibold">{t('settings.payComponents.cols.prorationEa')}</th>
                <th className="px-4 py-3 text-left font-semibold">{t('common.status')}</th>
                <th className="px-4 py-3 text-right font-semibold">{t('common.actions')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
              {filteredComponents.map((comp) => (
                <tr key={comp.id} className="hover:bg-gray-50/50 dark:hover:bg-slate-800/30">
                  <td className="px-4 py-3">
                    <div className="flex items-center gap-2">
                      <span className="font-mono text-xs text-gray-600 dark:text-slate-400">
                        {comp.code}
                      </span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">
                        {comp.name}
                      </span>
                      {comp.is_system && (
                        <span className="inline-flex items-center rounded-full bg-slate-100 dark:bg-slate-800 px-2 py-0.5 text-[11px] font-medium text-slate-600 dark:text-slate-300">
                          {t('settings.codeSetup.systemBadge')}
                        </span>
                      )}
                    </div>
                    {comp.description && (
                      <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5">{comp.description}</p>
                    )}
                  </td>
                  <td className="px-4 py-3">
                    <span
                      className={`badge ${
                        comp.category === 'earning' ? 'badge-approved' : 'badge-rejected'
                      }`}
                    >
                      {t(`settings.payComponents.categories.${comp.category}`)}
                    </span>
                    <div className="text-xs text-gray-500 dark:text-slate-400 mt-1 font-mono">
                      {comp.item_type}
                    </div>
                  </td>
                  <td className="px-4 py-3">
                    {comp.category === 'earning' ? (
                      <div className="flex flex-wrap gap-1 text-[11px]">
                        {comp.subject_to_epf && (
                          <span className="rounded bg-emerald-50 dark:bg-emerald-500/15 px-1.5 py-0.5 font-medium text-emerald-700 dark:text-emerald-300">
                            {t('platformAdmin.statutory.domains.epf')}
                          </span>
                        )}
                        {comp.subject_to_socso && (
                          <span className="rounded bg-blue-50 dark:bg-blue-500/15 px-1.5 py-0.5 font-medium text-blue-700 dark:text-blue-300">
                            {t('platformAdmin.statutory.domains.socso')}
                          </span>
                        )}
                        {comp.subject_to_eis && (
                          <span className="rounded bg-indigo-50 dark:bg-indigo-500/15 px-1.5 py-0.5 font-medium text-indigo-700 dark:text-indigo-300">
                            {t('platformAdmin.statutory.domains.eis')}
                          </span>
                        )}
                        {comp.subject_to_pcb && (
                          <span className="rounded bg-amber-50 dark:bg-amber-500/15 px-1.5 py-0.5 font-medium text-amber-700 dark:text-amber-300">
                            {t('platformAdmin.statutory.domains.pcb')}
                          </span>
                        )}
                        {comp.subject_to_hrdf && (
                          <span className="rounded bg-purple-50 dark:bg-purple-500/15 px-1.5 py-0.5 font-medium text-purple-700 dark:text-purple-300">
                            {t('reports.statutoryFiles.hrdf')}
                          </span>
                        )}
                        {!comp.subject_to_epf &&
                          !comp.subject_to_socso &&
                          !comp.subject_to_eis &&
                          !comp.subject_to_pcb &&
                          !comp.subject_to_hrdf && (
                            <span className="text-gray-500 dark:text-slate-400">
                              {t('settings.payComponents.exemptAll')}
                            </span>
                          )}
                      </div>
                    ) : (
                      <span className="text-xs text-gray-500 dark:text-slate-400">
                        {t('settings.payComponents.notApplicable')}
                      </span>
                    )}
                    {comp.tax_exempt_cap_sen != null && (
                      <div className="text-[11px] text-gray-500 dark:text-slate-400 mt-1">
                        {t('settings.payComponents.capLabel', {
                          amount: formatMYR(comp.tax_exempt_cap_sen),
                        })}
                      </div>
                    )}
                  </td>
                  <td className="px-4 py-3 text-xs text-gray-700 dark:text-slate-300">
                    <div>{t(`settings.payComponents.prorationModes.${comp.proration_mode}`)}</div>
                    {(comp.ea_form_box || comp.gl_account_code) && (
                      <div className="text-gray-500 dark:text-slate-400 mt-0.5 font-mono">
                        {[comp.ea_form_box, comp.gl_account_code].filter(Boolean).join(' · ')}
                      </div>
                    )}
                  </td>
                  <td className="px-4 py-3">
                    <span
                      className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium ${
                        comp.is_active
                          ? 'bg-emerald-50 dark:bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                          : 'bg-gray-100 dark:bg-slate-800 text-gray-600 dark:text-slate-400'
                      }`}
                    >
                      {comp.is_active ? t('common.active') : t('common.inactive')}
                    </span>
                  </td>
                  <td className="px-4 py-3 text-right whitespace-nowrap">
                    <div className="inline-flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => openEdit(comp)}
                        className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs"
                      >
                        <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('common.edit')}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDelete(comp)}
                        disabled={deleteMutation.isPending}
                        className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs text-red-600 dark:text-red-400"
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
        title={
          editing
            ? t('settings.payComponents.editTitle')
            : t('settings.payComponents.createTitle')
        }
        maxWidth="max-w-2xl"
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

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('settings.payComponents.fields.code')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                  disabled={Boolean(editing?.is_system)}
                  className="form-input font-mono disabled:opacity-60"
                  placeholder="TRANSPORT_ALLOWANCE"
                  required
                />
              )}
            </FormField>
            <FormField label={t('settings.payComponents.fields.name')} required>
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
          </div>

          <FormField label={t('settings.payComponents.fields.description')}>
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
            <FormField label={t('settings.payComponents.fields.category')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={category}
                  onChange={(e) =>
                    handleCategoryChange(e.target.value as 'earning' | 'deduction')
                  }
                  disabled={Boolean(editing?.is_system)}
                  className="form-input disabled:opacity-60"
                >
                  <option value="earning">{t('settings.payComponents.categories.earning')}</option>
                  <option value="deduction">{t('settings.payComponents.categories.deduction')}</option>
                </select>
              )}
            </FormField>
            <FormField label={t('settings.payComponents.fields.itemType')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={itemType}
                  onChange={(e) => setItemType(e.target.value)}
                  disabled={Boolean(editing?.is_system)}
                  className="form-input disabled:opacity-60"
                >
                  {category === 'earning' ? (
                    <>
                      <option value="monthly_allowance">{t('settings.payComponents.itemTypes.monthly_allowance')}</option>
                      <option value="bonus">{t('settings.payComponents.itemTypes.bonus')}</option>
                      <option value="other_earning">{t('settings.payComponents.itemTypes.other_earning')}</option>
                    </>
                  ) : (
                    <option value="manual_deduction">{t('settings.payComponents.itemTypes.manual_deduction')}</option>
                  )}
                </select>
              )}
            </FormField>
            <FormField label={t('settings.payComponents.fields.prorationMode')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={prorationMode}
                  onChange={(e) =>
                    setProrationMode(e.target.value as 'calendar_days' | 'none')
                  }
                  className="form-input"
                >
                  <option value="calendar_days">{t('settings.payComponents.prorationModes.calendar_days')}</option>
                  <option value="none">{t('settings.payComponents.prorationModes.none')}</option>
                </select>
              )}
            </FormField>
          </div>

          {category === 'earning' && (
            <div className="space-y-2 rounded-xl border border-gray-200 dark:border-slate-700 p-3">
              <p className="text-xs font-semibold uppercase tracking-wide text-gray-500 dark:text-slate-400">
                {t('settings.payComponents.statutoryTreatment')}
              </p>
              <div className="grid grid-cols-2 sm:grid-cols-5 gap-2 text-sm text-gray-700 dark:text-slate-300">
                <label className="inline-flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={subjectToEpf}
                    onChange={(e) => setSubjectToEpf(e.target.checked)}
                    className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('platformAdmin.statutory.domains.epf')}
                </label>
                <label className="inline-flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={subjectToSocso}
                    onChange={(e) => setSubjectToSocso(e.target.checked)}
                    className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('platformAdmin.statutory.domains.socso')}
                </label>
                <label className="inline-flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={subjectToEis}
                    onChange={(e) => setSubjectToEis(e.target.checked)}
                    className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('platformAdmin.statutory.domains.eis')}
                </label>
                <label className="inline-flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={subjectToPcb}
                    onChange={(e) => setSubjectToPcb(e.target.checked)}
                    className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('platformAdmin.statutory.domains.pcb')}
                </label>
                <label className="inline-flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={subjectToHrdf}
                    onChange={(e) => setSubjectToHrdf(e.target.checked)}
                    className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('reports.statutoryFiles.hrdf')}
                </label>
              </div>
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-4 gap-3">
            {category === 'earning' && (
              <FormField label={t('settings.payComponents.fields.taxExemptCapRm')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="number"
                    min="0"
                    step="0.01"
                    inputMode="decimal"
                    value={taxExemptCapRm}
                    onChange={(e) => setTaxExemptCapRm(e.target.value)}
                    className="form-input tabular-nums"
                    placeholder="0.00"
                  />
                )}
              </FormField>
            )}
            <FormField label={t('settings.payComponents.fields.eaFormBox')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={eaFormBox}
                  onChange={(e) => setEaFormBox(e.target.value)}
                  className="form-input font-mono"
                  placeholder="B1(b)" // i18n-ok: Malaysian Borang EA field reference
                />
              )}
            </FormField>
            <FormField label={t('settings.payComponents.fields.glAccountCode')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={glAccountCode}
                  onChange={(e) => setGlAccountCode(e.target.value)}
                  className="form-input font-mono"
                />
              )}
            </FormField>
            <FormField label={t('settings.payComponents.fields.sortOrder')}>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  value={sortOrder}
                  onChange={(e) => setSortOrder(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>

          {editing && (
            <label className="inline-flex items-center gap-2 text-sm text-gray-700 dark:text-slate-300">
              <input
                type="checkbox"
                checked={isActive}
                onChange={(e) => setIsActive(e.target.checked)}
                className="h-4 w-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
              />
              {t('common.active')}
            </label>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setModalOpen(false)}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={saveMutation.isPending}
              className="btn-primary"
            >
              {saveMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {editing ? t('common.save') : t('common.create')}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
