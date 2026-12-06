import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Ban, Download, FileSpreadsheet, Plus, Trash2 } from 'lucide-react';
import {
  createCp38Directive,
  createTp1Claim,
  createTp3Record,
  deactivateCp38Directive,
  deleteTp1Claim,
  getTp1Catalog,
  listCp38Directives,
  listTp1Claims,
  listTp3Records,
} from '@/api/employees';
import { downloadCp22Form, downloadCp22aForm } from '@/api/reports';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';
import { formatDate } from '@/lib/format';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';

type TaxTab = 'tp1' | 'cp38' | 'tp3';

export function EmployeeTaxRecordsSection({
  employeeId,
  canEdit,
  canExportStatutory = false,
  dateResigned = null,
}: {
  employeeId: string;
  canEdit: boolean;
  canExportStatutory?: boolean;
  dateResigned?: string | null;
}) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const toast = useToast();
  const queryClient = useQueryClient();

  const currentYear = new Date().getFullYear();
  const resignedYear = dateResigned ? Number(dateResigned.slice(0, 4)) : NaN;
  const defaultYear = Number.isFinite(resignedYear) && resignedYear > 2000 ? resignedYear : currentYear;
  const [tab, setTab] = useState<TaxTab>('tp1');
  const [taxYear, setTaxYear] = useState(defaultYear);
  const [downloadingForm, setDownloadingForm] = useState<'cp22' | 'cp22a' | null>(null);

  useEffect(() => {
    setTaxYear(defaultYear);
  }, [employeeId, defaultYear]);

  // TP1 modal
  const [showTp1Modal, setShowTp1Modal] = useState(false);
  const [tp1Month, setTp1Month] = useState(new Date().getMonth() + 1);
  const [tp1Code, setTp1Code] = useState('');
  const [tp1AmountRm, setTp1AmountRm] = useState('');
  const [tp1Desc, setTp1Desc] = useState('');
  const [tp1Ref, setTp1Ref] = useState('');

  // CP38 modal
  const [showCp38Modal, setShowCp38Modal] = useState(false);
  const [cp38Ref, setCp38Ref] = useState('');
  const [cp38AmountRm, setCp38AmountRm] = useState('');
  const [cp38StartMonth, setCp38StartMonth] = useState(1);
  const [cp38EndMonth, setCp38EndMonth] = useState(12);
  const [cp38Notes, setCp38Notes] = useState('');

  // TP3 modal
  const [showTp3Modal, setShowTp3Modal] = useState(false);
  const [tp3Year, setTp3Year] = useState(currentYear);
  const [tp3Employer, setTp3Employer] = useState('');
  const [tp3IncomeRm, setTp3IncomeRm] = useState('0.00');
  const [tp3EpfRm, setTp3EpfRm] = useState('0.00');
  const [tp3PcbRm, setTp3PcbRm] = useState('0.00');
  const [tp3SocsoRm, setTp3SocsoRm] = useState('0.00');
  const [tp3ZakatRm, setTp3ZakatRm] = useState('0.00');

  const tp1Query = useQuery({
    queryKey: ['employeeTp1', employeeId, taxYear],
    queryFn: () => listTp1Claims(employeeId, taxYear),
  });

  const cp38Query = useQuery({
    queryKey: ['employeeCp38', employeeId, taxYear],
    queryFn: () => listCp38Directives(employeeId, taxYear),
  });

  const tp3Query = useQuery({
    queryKey: ['employeeTp3', employeeId],
    queryFn: () => listTp3Records(employeeId),
  });

  const tp1CatalogQuery = useQuery({
    queryKey: ['tp1Catalog'],
    queryFn: getTp1Catalog,
    enabled: canEdit,
  });

  const deleteTp1Mutation = useMutation({
    mutationFn: (claimId: string) => deleteTp1Claim(employeeId, claimId),
    onSuccess: async () => {
      toast.success(t('employees.taxRecords.tp1Deleted'));
      await queryClient.invalidateQueries({ queryKey: ['employeeTp1', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.taxRecords.deleteFailed'))),
  });

  const createTp1Mutation = useMutation({
    mutationFn: () => {
      const amountSen = parseRmToSen(tp1AmountRm);
      if (amountSen === null) {
        throw new Error(t('employees.taxRecords.invalidAmount'));
      }
      return createTp1Claim(employeeId, {
        tax_year: taxYear,
        claim_month: tp1Month,
        relief_code: tp1Code.trim(),
        amount_sen: amountSen,
        description: tp1Desc.trim() || undefined,
        source_reference: tp1Ref.trim() || undefined,
      });
    },
    onSuccess: async () => {
      toast.success(t('employees.taxRecords.tp1Saved'));
      setShowTp1Modal(false);
      setTp1Code('');
      setTp1AmountRm('');
      setTp1Desc('');
      setTp1Ref('');
      await queryClient.invalidateQueries({ queryKey: ['employeeTp1', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.taxRecords.saveFailed'))),
  });

  const createCp38Mutation = useMutation({
    mutationFn: () => {
      const amountSen = parseRmToSen(cp38AmountRm);
      if (amountSen === null || amountSen <= 0) {
        throw new Error(t('employees.taxRecords.invalidPositiveAmount'));
      }
      return createCp38Directive(employeeId, {
        tax_year: taxYear,
        directive_reference: cp38Ref.trim(),
        monthly_amount: amountSen,
        start_month: cp38StartMonth,
        end_month: cp38EndMonth,
        notes: cp38Notes.trim() || undefined,
      });
    },
    onSuccess: async () => {
      toast.success(t('employees.taxRecords.cp38Saved'));
      setShowCp38Modal(false);
      setCp38Ref('');
      setCp38AmountRm('');
      setCp38Notes('');
      await queryClient.invalidateQueries({ queryKey: ['employeeCp38', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.taxRecords.saveFailed'))),
  });

  const deactivateCp38Mutation = useMutation({
    mutationFn: (directiveId: string) => deactivateCp38Directive(employeeId, directiveId),
    onSuccess: async () => {
      toast.success(t('employees.taxRecords.cp38Deactivated'));
      await queryClient.invalidateQueries({ queryKey: ['employeeCp38', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.taxRecords.saveFailed'))),
  });

  const createTp3Mutation = useMutation({
    mutationFn: () => {
      const income = parseRmToSen(tp3IncomeRm);
      const epf = parseRmToSen(tp3EpfRm);
      const pcb = parseRmToSen(tp3PcbRm);
      const socso = parseRmToSen(tp3SocsoRm);
      const zakat = parseRmToSen(tp3ZakatRm);
      if (income === null || epf === null || pcb === null || socso === null || zakat === null) {
        throw new Error(t('employees.taxRecords.invalidAmount'));
      }
      return createTp3Record(employeeId, {
        tax_year: tp3Year,
        previous_employer_name: tp3Employer.trim() || undefined,
        previous_income_ytd: income,
        previous_epf_ytd: epf,
        previous_pcb_ytd: pcb,
        previous_socso_ytd: socso,
        previous_zakat_ytd: zakat,
      });
    },
    onSuccess: async () => {
      toast.success(t('employees.taxRecords.tp3Saved'));
      setShowTp3Modal(false);
      await queryClient.invalidateQueries({ queryKey: ['employeeTp3', employeeId] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('employees.taxRecords.saveFailed'))),
  });

  const yearChoices = Array.from(
    new Set([currentYear - 1, currentYear, currentYear + 1, defaultYear]),
  ).sort((a, b) => a - b);

  return (
    <section className="card space-y-4">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <h2 className="text-lg font-semibold text-gray-900 dark:text-slate-100 flex items-center gap-2">
          <FileSpreadsheet className="w-4 h-4" aria-hidden="true" />
          {t('employees.taxRecords.title')}
        </h2>
        <div className="flex flex-wrap items-center gap-2">
          {tab !== 'tp3' && (
            <select
              value={taxYear}
              onChange={(e) => setTaxYear(Number(e.target.value))}
              aria-label={t('payroll.openingBalances.taxYear')}
              className="form-input !w-auto min-h-9 !py-1.5 text-xs tabular-nums"
            >
              {yearChoices.map((y) => (
                <option key={y} value={y}>
                  {y}
                </option>
              ))}
            </select>
          )}
          {canEdit && tab === 'tp1' && (
            <button
              type="button"
              onClick={() => setShowTp1Modal(true)}
              className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs"
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              {t('employees.taxRecords.addTp1')}
            </button>
          )}
          {canEdit && tab === 'cp38' && (
            <button
              type="button"
              onClick={() => setShowCp38Modal(true)}
              className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs"
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              {t('employees.taxRecords.addCp38')}
            </button>
          )}
          {canEdit && tab === 'tp3' && (
            <button
              type="button"
              onClick={() => {
                setTp3Year(taxYear);
                setShowTp3Modal(true);
              }}
              className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs"
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              {t('employees.taxRecords.addTp3')}
            </button>
          )}
          {canExportStatutory && (
            <>
              <button
                type="button"
                disabled={downloadingForm !== null}
                onClick={async () => {
                  setDownloadingForm('cp22');
                  try {
                    await downloadCp22Form(employeeId);
                    toast.success(t('employees.taxRecords.cp22Downloaded'));
                  } catch (err) {
                    toast.error(getErrorMessage(err, t('employees.taxRecords.cp22DownloadFailed')));
                  } finally {
                    setDownloadingForm(null);
                  }
                }}
                className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs"
              >
                <Download className="w-3.5 h-3.5" aria-hidden="true" />
                {t('employees.taxRecords.downloadCp22')}
              </button>
              <button
                type="button"
                disabled={downloadingForm !== null || !dateResigned}
                title={!dateResigned ? t('employees.taxRecords.cp22aNeedsResignation') : undefined}
                onClick={async () => {
                  setDownloadingForm('cp22a');
                  try {
                    await downloadCp22aForm(employeeId, taxYear);
                    toast.success(t('employees.taxRecords.cp22aDownloaded'));
                  } catch (err) {
                    toast.error(getErrorMessage(err, t('employees.taxRecords.cp22DownloadFailed')));
                  } finally {
                    setDownloadingForm(null);
                  }
                }}
                className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs disabled:opacity-50 disabled:cursor-not-allowed"
              >
                <Download className="w-3.5 h-3.5" aria-hidden="true" />
                {t('employees.taxRecords.downloadCp22a')}
              </button>
            </>
          )}
        </div>
      </div>

      <div className="flex gap-2 border-b border-gray-100 dark:border-slate-800 pb-2 overflow-x-auto">
        {(['tp1', 'cp38', 'tp3'] as const).map((key) => (
          <button
            key={key}
            type="button"
            onClick={() => setTab(key)}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold whitespace-nowrap min-h-9 transition-colors ${
              tab === key
                ? 'bg-[var(--accent-1)] text-white'
                : 'text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800'
            }`}
          >
            {t(`employees.taxRecords.tabs.${key}`)}
          </button>
        ))}
      </div>

      {tab === 'tp1' && (
        <div>
          {(tp1Query.data ?? []).length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('employees.taxRecords.emptyTp1', { year: taxYear })}
            </p>
          ) : (
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              {tp1Query.data!.map((c) => (
                <div key={c.id} className="py-2.5 flex items-center justify-between gap-3 text-sm">
                  <div className="min-w-0">
                    <div className="font-medium text-gray-900 dark:text-slate-100">
                      {c.relief_code} · {t('employees.taxRecords.monthLabel', { month: c.claim_month })}
                    </div>
                    {(c.description || c.source_reference) && (
                      <div className="text-xs text-gray-500 dark:text-slate-400 truncate">
                        {[c.description, c.source_reference].filter(Boolean).join(' · ')}
                      </div>
                    )}
                  </div>
                  <div className="flex items-center gap-2">
                    <span className="font-semibold tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                      {formatMYR(c.amount_sen)}
                    </span>
                    {canEdit && (
                      <button
                        type="button"
                        disabled={deleteTp1Mutation.isPending}
                        onClick={async () => {
                          const ok = await confirm({
                            title: t('employees.taxRecords.deleteTp1Title'),
                            description: t('employees.taxRecords.deleteTp1Body', {
                              code: c.relief_code,
                              amount: formatMYR(c.amount_sen),
                            }),
                            confirmLabel: t('common.delete'),
                            variant: 'danger',
                          });
                          if (ok) deleteTp1Mutation.mutate(c.id);
                        }}
                        aria-label={t('common.delete')}
                        className="btn-secondary min-h-8 !py-1 !px-2 !text-xs text-red-600 dark:text-red-400"
                      >
                        <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {tab === 'cp38' && (
        <div>
          {(cp38Query.data ?? []).length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('employees.taxRecords.emptyCp38', { year: taxYear })}
            </p>
          ) : (
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              {cp38Query.data!.map((d) => (
                <div key={d.id} className="py-2.5 flex flex-wrap items-center justify-between gap-3 text-sm">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-gray-900 dark:text-slate-100">
                        {d.directive_reference}
                      </span>
                      <span
                        className={`px-2 py-0.5 rounded-full text-[11px] font-medium ${
                          d.is_active
                            ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300'
                            : 'bg-gray-100 text-gray-600 dark:bg-slate-800 dark:text-slate-400'
                        }`}
                      >
                        {d.is_active ? t('common.active') : t('common.inactive')}
                      </span>
                    </div>
                    <div className="text-xs text-gray-500 dark:text-slate-400">
                      {t('employees.taxRecords.cp38Window', {
                        start: d.start_month,
                        end: d.end_month,
                        year: d.tax_year,
                      })}
                      {d.notes ? ` · ${d.notes}` : ''}
                    </div>
                  </div>
                  <div className="flex items-center gap-3">
                    <span className="font-semibold tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                      {formatMYR(d.monthly_amount)}
                    </span>
                    {canEdit && d.is_active && (
                      <button
                        type="button"
                        disabled={deactivateCp38Mutation.isPending}
                        onClick={async () => {
                          const ok = await confirm({
                            title: t('employees.taxRecords.deactivateCp38Title'),
                            description: t('employees.taxRecords.deactivateCp38Body', {
                              ref: d.directive_reference,
                            }),
                            confirmLabel: t('employees.taxRecords.deactivateAction'),
                            variant: 'warning',
                          });
                          if (ok) deactivateCp38Mutation.mutate(d.id);
                        }}
                        className="btn-secondary min-h-9 !py-1 !px-2.5 !text-xs text-red-600 dark:text-red-400"
                      >
                        <Ban className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('employees.taxRecords.deactivateAction')}
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {tab === 'tp3' && (
        <div>
          {(tp3Query.data ?? []).length === 0 ? (
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('employees.taxRecords.emptyTp3')}
            </p>
          ) : (
            <div className="space-y-2.5">
              {tp3Query.data!.map((rec) => (
                <div
                  key={rec.id}
                  className="rounded-xl border border-gray-100 dark:border-slate-800 p-3 text-xs space-y-2"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="text-sm font-semibold text-gray-900 dark:text-slate-100">
                      {rec.tax_year} · {rec.previous_employer_name || t('employees.taxRecords.priorEmployerUnknown')}
                    </span>
                    <span className="text-gray-500 dark:text-slate-400 tabular-nums">
                      {formatDate(rec.created_at)}
                    </span>
                  </div>
                  <div className="grid grid-cols-2 sm:grid-cols-5 gap-2 tabular-nums">
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('employees.taxRecords.tp3Income')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(rec.previous_income_ytd)}</span>
                    </div>
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('employees.taxRecords.tp3Epf')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(rec.previous_epf_ytd)}</span>
                    </div>
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('employees.taxRecords.tp3Pcb')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(rec.previous_pcb_ytd)}</span>
                    </div>
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('employees.taxRecords.tp3Socso')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(rec.previous_socso_ytd)}</span>
                    </div>
                    <div>
                      <span className="text-gray-500 dark:text-slate-400 block">{t('employees.taxRecords.tp3Zakat')}</span>
                      <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(rec.previous_zakat_ytd)}</span>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* TP1 Modal */}
      <Modal
        open={showTp1Modal}
        onClose={() => setShowTp1Modal(false)}
        title={t('employees.taxRecords.addTp1')}
        footer={
          <div className="flex justify-end gap-2">
            <button type="button" onClick={() => setShowTp1Modal(false)} className="btn-secondary min-h-10">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={!tp1Code.trim() || !tp1AmountRm.trim() || createTp1Mutation.isPending}
              onClick={() => createTp1Mutation.mutate()}
              className="btn-primary min-h-10 disabled:opacity-50"
            >
              {t('common.save')}
            </button>
          </div>
        }
      >
        <div className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <FormField label={t('employees.taxRecords.claimMonth')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={tp1Month}
                  onChange={(e) => setTp1Month(Number(e.target.value))}
                  className="form-input"
                >
                  {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              )}
            </FormField>
            <FormField label={t('employees.taxRecords.reliefCode')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={tp1Code}
                  onChange={(e) => setTp1Code(e.target.value)}
                  className="form-input"
                >
                  <option value="">{t('common.select')}</option>
                  {(tp1CatalogQuery.data ?? []).map((item) => (
                    <option key={item.code} value={item.code}>
                      {item.label}
                      {item.annual_cap_sen != null ? ` (${formatMYR(item.annual_cap_sen)})` : ''}
                    </option>
                  ))}
                  <option value="OTHER_TP1">{t('employees.taxRecords.otherTp1')}</option>
                </select>
              )}
            </FormField>
          </div>
          <FormField label={t('payroll.process.amountRm')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                inputMode="decimal"
                value={tp1AmountRm}
                onChange={(e) => setTp1AmountRm(e.target.value)}
                placeholder="0.00"
                className="form-input tabular-nums"
              />
            )}
          </FormField>
          <FormField label={t('payroll.process.description')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={tp1Desc}
                onChange={(e) => setTp1Desc(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>
          <FormField label={t('employees.taxRecords.sourceRef')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={tp1Ref}
                onChange={(e) => setTp1Ref(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>
        </div>
      </Modal>

      {/* CP38 Modal */}
      <Modal
        open={showCp38Modal}
        onClose={() => setShowCp38Modal(false)}
        title={t('employees.taxRecords.addCp38')}
        footer={
          <div className="flex justify-end gap-2">
            <button type="button" onClick={() => setShowCp38Modal(false)} className="btn-secondary min-h-10">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={!cp38Ref.trim() || !cp38AmountRm.trim() || createCp38Mutation.isPending}
              onClick={() => createCp38Mutation.mutate()}
              className="btn-primary min-h-10 disabled:opacity-50"
            >
              {t('common.save')}
            </button>
          </div>
        }
      >
        <div className="space-y-4">
          <FormField label={t('employees.taxRecords.directiveRef')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={cp38Ref}
                onChange={(e) => setCp38Ref(e.target.value)}
                placeholder="LHDN-CP38-2026-001" // i18n-ok: statutory directive reference example
                className="form-input"
              />
            )}
          </FormField>
          <FormField label={t('employees.taxRecords.monthlyAmountRm')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                inputMode="decimal"
                value={cp38AmountRm}
                onChange={(e) => setCp38AmountRm(e.target.value)}
                placeholder="0.00"
                className="form-input tabular-nums"
              />
            )}
          </FormField>
          <div className="grid grid-cols-2 gap-3">
            <FormField label={t('employees.taxRecords.startMonth')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={cp38StartMonth}
                  onChange={(e) => setCp38StartMonth(Number(e.target.value))}
                  className="form-input"
                >
                  {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              )}
            </FormField>
            <FormField label={t('employees.taxRecords.endMonth')} required>
              {(aria) => (
                <select
                  {...aria}
                  value={cp38EndMonth}
                  onChange={(e) => setCp38EndMonth(Number(e.target.value))}
                  className="form-input"
                >
                  {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              )}
            </FormField>
          </div>
          <FormField label={t('payroll.process.notesLabel')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={cp38Notes}
                onChange={(e) => setCp38Notes(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>
        </div>
      </Modal>

      {/* TP3 Modal */}
      <Modal
        open={showTp3Modal}
        onClose={() => setShowTp3Modal(false)}
        title={t('employees.taxRecords.addTp3')}
        footer={
          <div className="flex justify-end gap-2">
            <button type="button" onClick={() => setShowTp3Modal(false)} className="btn-secondary min-h-10">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={createTp3Mutation.isPending}
              onClick={() => createTp3Mutation.mutate()}
              className="btn-primary min-h-10 disabled:opacity-50"
            >
              {t('common.save')}
            </button>
          </div>
        }
      >
        <div className="space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <FormField label={t('payroll.openingBalances.taxYear')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  min={2000}
                  max={2200}
                  value={tp3Year}
                  onChange={(e) => setTp3Year(Number(e.target.value) || currentYear)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={t('employees.taxRecords.priorEmployer')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={tp3Employer}
                  onChange={(e) => setTp3Employer(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <FormField label={`${t('employees.taxRecords.tp3Income')} (RM)`} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="decimal"
                  value={tp3IncomeRm}
                  onChange={(e) => setTp3IncomeRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={`${t('employees.taxRecords.tp3Epf')} (RM)`} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="decimal"
                  value={tp3EpfRm}
                  onChange={(e) => setTp3EpfRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={`${t('employees.taxRecords.tp3Pcb')} (RM)`} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="decimal"
                  value={tp3PcbRm}
                  onChange={(e) => setTp3PcbRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={`${t('employees.taxRecords.tp3Socso')} (RM)`} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="decimal"
                  value={tp3SocsoRm}
                  onChange={(e) => setTp3SocsoRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
            <FormField label={`${t('employees.taxRecords.tp3Zakat')} (RM)`}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="decimal"
                  value={tp3ZakatRm}
                  onChange={(e) => setTp3ZakatRm(e.target.value)}
                  className="form-input tabular-nums"
                />
              )}
            </FormField>
          </div>
        </div>
      </Modal>
    </section>
  );
}
