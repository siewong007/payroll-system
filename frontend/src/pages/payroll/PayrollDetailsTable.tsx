import { useTranslation } from 'react-i18next';
import { ChevronRight, Download, Loader2, Pencil, Save, X } from 'lucide-react';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { formatMYR } from '@/lib/utils';
import type { PayrollSummary } from '@/types';
import type { RefObject } from 'react';

export function PayrollDetailsTable({
  items,
  canEditPcb,
  pcbError,
  editingPcbEmployeeId,
  pcbInputRef,
  pcbInput,
  setPcbInput,
  updatePcbPending,
  onSelectEmployee,
  onStartEditPcb,
  onSavePcb,
  onCancelEditPcb,
  canDownloadPayslip = false,
  downloadingEmployeeId = null,
  onDownloadPayslip,
}: {
  items: PayrollSummary['items'];
  canEditPcb: boolean;
  pcbError: string;
  editingPcbEmployeeId: string | null;
  pcbInputRef: RefObject<HTMLInputElement | null>;
  pcbInput: string;
  setPcbInput: (v: string) => void;
  updatePcbPending: boolean;
  onSelectEmployee: (employeeId: string) => void;
  onStartEditPcb: (employeeId: string, pcbAmount: number) => void;
  onSavePcb: (employeeId: string) => void;
  onCancelEditPcb: () => void;
  canDownloadPayslip?: boolean;
  downloadingEmployeeId?: string | null;
  onDownloadPayslip?: (employeeId: string) => void;
}) {
  const { t } = useTranslation();
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  return (
    <div className="card overflow-hidden !p-0">
        <div className="px-4 sm:px-6 py-4 border-b border-gray-200 dark:border-slate-800">
          <h2 className="font-semibold text-gray-900 dark:text-slate-100">{t('payroll.detail.breakdownTitle')}</h2>
          <p className="mt-1 text-sm text-gray-500 dark:text-slate-400">
            {t('payroll.detail.breakdownBody')}
            {canEditPcb && ` ${t('payroll.detail.breakdownPcbHint')}`}
          </p>
          {pcbError && (
            <div
              className="mt-3 rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
              role="alert"
            >
              {pcbError}
            </div>
          )}
        </div>
        {isDesktop ? (
        <div className="overflow-x-auto">
          <table className="w-full">
            <thead className="bg-[var(--surface-subtle)] border-b border-[var(--border)]">
              <tr>
                <th className="sticky left-0 z-10 bg-[var(--surface-subtle)] text-left px-4 py-3 text-xs font-medium text-[var(--muted-foreground)] uppercase whitespace-nowrap max-w-[160px] sm:max-w-xs">
                  {t('employees.columns.employee')}
                </th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.basic')}</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.allowances')}</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.ot')}</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.gross')}</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">EPF</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">SOCSO</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">EIS</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">PCB</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.deductions')}</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.claims')}</th>
                <th className="text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('payroll.cols.net')}</th>
                {canDownloadPayslip && onDownloadPayslip && (
                  <th className="no-print text-right px-4 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">
                    {t('payroll.cols.payslip')}
                  </th>
                )}
              </tr>
            </thead>
            <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
              {items.map((item) => (
                <tr key={item.employee_id} className="group hover:bg-gray-50 dark:hover:bg-slate-800/50">
                  <td className="sticky left-0 z-10 bg-[var(--card)] group-hover:bg-[var(--surface-subtle)] px-4 py-3 max-w-[160px] sm:max-w-xs whitespace-nowrap transition-colors">
                    <button
                      type="button"
                      onClick={() => onSelectEmployee(item.employee_id)}
                      className="text-left min-h-11 max-w-full py-1 rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-1)]"
                    >
                      <div className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate underline decoration-gray-300 dark:decoration-slate-600 underline-offset-2 hover:decoration-gray-900 dark:hover:decoration-slate-200">
                        {item.employee_name}
                      </div>
                      <div className="text-xs text-gray-500 dark:text-slate-400 truncate">{item.employee_number}</div>
                    </button>
                  </td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(item.basic_salary)}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{item.total_allowances > 0 ? formatMYR(item.total_allowances) : '\u2014'}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{item.total_overtime > 0 ? formatMYR(item.total_overtime) : '\u2014'}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(item.gross_salary)}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(item.epf_employee)}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(item.socso_employee)}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">{formatMYR(item.eis_employee)}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
                    {editingPcbEmployeeId === item.employee_id ? (
                      <div className="no-print flex min-w-44 items-center justify-end gap-1.5">
                        <input
                          ref={pcbInputRef}
                          type="number"
                          inputMode="decimal"
                          min="0"
                          step="0.01"
                          value={pcbInput}
                          onChange={(e) => setPcbInput(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              onSavePcb(item.employee_id);
                            } else if (e.key === 'Escape') {
                              e.preventDefault();
                              onCancelEditPcb();
                            }
                          }}
                          aria-label={t('payroll.detail.pcbInputLabel', { name: item.employee_name })}
                          className="w-24 rounded-lg border border-gray-300 dark:border-slate-700 bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 px-2 py-1.5 min-h-11 sm:min-h-9 text-right text-base sm:text-sm tabular-nums outline-none focus:border-[var(--accent-1)] focus:ring-1 focus:ring-[var(--accent-1)]"
                        />
                        <button
                          type="button"
                          onClick={() => onSavePcb(item.employee_id)}
                          disabled={updatePcbPending}
                          className="inline-flex min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 items-center justify-center rounded-lg text-emerald-600 dark:text-emerald-400 hover:bg-emerald-50 dark:hover:bg-emerald-950/30 disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                          aria-label={t('payroll.detail.savePcb')}
                          title={t('payroll.detail.savePcb')}
                        >
                          {updatePcbPending ? (
                            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                          ) : (
                            <Save className="w-4 h-4" aria-hidden="true" />
                          )}
                        </button>
                        <button
                          type="button"
                          onClick={onCancelEditPcb}
                          className="inline-flex min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:bg-gray-100 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                          aria-label={t('payroll.detail.cancelPcbEdit')}
                          title={t('payroll.detail.cancelPcbEdit')}
                        >
                          <X className="w-4 h-4" aria-hidden="true" />
                        </button>
                      </div>
                    ) : (
                      <div className="flex items-center justify-end gap-1.5">
                        <span>{formatMYR(item.pcb_amount)}</span>
                        {canEditPcb && (
                          <button
                            type="button"
                            onClick={() => onStartEditPcb(item.employee_id, item.pcb_amount)}
                            className="no-print inline-flex min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:bg-gray-100 dark:hover:bg-slate-800 hover:text-gray-900 dark:hover:text-slate-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                            aria-label={t('payroll.detail.editPcb')}
                            title={t('payroll.detail.editPcb')}
                          >
                            <Pencil className="w-4 h-4" aria-hidden="true" />
                          </button>
                        )}
                      </div>
                    )}
                  </td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap text-red-600 dark:text-red-400">{formatMYR(item.total_deductions)}</td>
                  <td className="px-4 py-3 text-sm text-right tabular-nums whitespace-nowrap">
                    {item.total_claims > 0 ? <span className="text-blue-600 dark:text-blue-400">{formatMYR(item.total_claims)}</span> : '\u2014'}
                  </td>
                  <td className="px-4 py-3 text-sm text-right font-bold tabular-nums whitespace-nowrap text-emerald-700 dark:text-emerald-400">{formatMYR(item.net_salary)}</td>
                  {canDownloadPayslip && onDownloadPayslip && (
                    <td className="no-print px-4 py-3 text-right whitespace-nowrap">
                      <button
                        type="button"
                        onClick={() => onDownloadPayslip(item.employee_id)}
                        disabled={downloadingEmployeeId !== null}
                        aria-label={t('payroll.detail.downloadEmployeePayslip', { name: item.employee_name })}
                        title={t('payroll.detail.downloadEmployeePayslip', { name: item.employee_name })}
                        className="inline-flex min-h-9 min-w-9 items-center justify-center rounded-lg text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800 disabled:opacity-50"
                      >
                        {downloadingEmployeeId === item.employee_id ? (
                          <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                        ) : (
                          <Download className="w-4 h-4" aria-hidden="true" />
                        )}
                      </button>
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        ) : (
        <div className="divide-y divide-gray-100 dark:divide-slate-800">
          {items.map((item) => (
            <div key={item.employee_id} className="p-4 space-y-2.5">
              <div className="flex items-start justify-between gap-2">
                <button
                  type="button"
                  onClick={() => onSelectEmployee(item.employee_id)}
                  className="text-left min-h-11 min-w-0 flex-1 flex items-center justify-between gap-2 rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-1)]"
                >
                  <div className="min-w-0">
                    <div className="text-sm font-semibold text-gray-900 dark:text-slate-100 truncate underline decoration-gray-300 dark:decoration-slate-600 underline-offset-2">
                      {item.employee_name}
                    </div>
                    <div className="text-xs text-gray-500 dark:text-slate-400 truncate">{item.employee_number}</div>
                  </div>
                  <div className="text-right shrink-0 flex items-center gap-1.5">
                    <span className="text-sm font-bold tabular-nums text-emerald-700 dark:text-emerald-400">
                      {formatMYR(item.net_salary)}
                    </span>
                    <ChevronRight className="w-4 h-4 text-[var(--muted-foreground)]" aria-hidden="true" />
                  </div>
                </button>
              </div>
              <div className="grid grid-cols-3 gap-2 text-xs tabular-nums">
                <div>
                  <span className="text-gray-500 dark:text-slate-400 block">{t('payroll.cols.gross')}</span>
                  <span className="font-medium text-gray-900 dark:text-slate-100">{formatMYR(item.gross_salary)}</span>
                </div>
                <div>
                  <span className="text-gray-500 dark:text-slate-400 block">{t('payroll.cols.deductions')}</span>
                  <span className="font-medium text-red-600 dark:text-red-400">{formatMYR(item.total_deductions)}</span>
                </div>
                <div className="text-right">
                  {/* i18n-ok: statutory abbreviations */}
                  <span className="text-gray-500 dark:text-slate-400 block">EPF / SOCSO / EIS</span>
                  <span className="font-medium text-gray-900 dark:text-slate-100">
                    {formatMYR(item.epf_employee + item.socso_employee + item.eis_employee)}
                  </span>
                </div>
              </div>
              <div className="flex items-center justify-between gap-2 pt-1 text-xs">
                <span className="text-gray-500 dark:text-slate-400">PCB</span>
                {editingPcbEmployeeId === item.employee_id ? (
                  <div className="no-print flex items-center gap-1.5">
                    <input
                      ref={pcbInputRef}
                      type="number"
                      inputMode="decimal"
                      min="0"
                      step="0.01"
                      value={pcbInput}
                      onChange={(e) => setPcbInput(e.target.value)}
                      aria-label={t('payroll.detail.pcbInputLabel', { name: item.employee_name })}
                      className="w-24 rounded-lg border border-gray-300 dark:border-slate-700 bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 px-2 py-1.5 min-h-11 text-right text-base tabular-nums outline-none focus:border-[var(--accent-1)] focus:ring-1 focus:ring-[var(--accent-1)]"
                    />
                    <button
                      type="button"
                      onClick={() => onSavePcb(item.employee_id)}
                      disabled={updatePcbPending}
                      className="inline-flex min-h-11 min-w-11 items-center justify-center rounded-lg text-emerald-600 dark:text-emerald-400 hover:bg-emerald-50 dark:hover:bg-emerald-950/30 disabled:opacity-50"
                      aria-label={t('payroll.detail.savePcb')}
                    >
                      {updatePcbPending ? <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" /> : <Save className="w-4 h-4" aria-hidden="true" />}
                    </button>
                    <button
                      type="button"
                      onClick={onCancelEditPcb}
                      className="inline-flex min-h-11 min-w-11 items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:bg-gray-100 dark:hover:bg-slate-800"
                      aria-label={t('payroll.detail.cancelPcbEdit')}
                    >
                      <X className="w-4 h-4" aria-hidden="true" />
                    </button>
                  </div>
                ) : (
                  <div className="flex items-center gap-1.5">
                    <span className="font-medium tabular-nums text-gray-900 dark:text-slate-100">{formatMYR(item.pcb_amount)}</span>
                    {canEditPcb && (
                      <button
                        type="button"
                        onClick={() => onStartEditPcb(item.employee_id, item.pcb_amount)}
                        className="no-print inline-flex min-h-11 min-w-11 items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:bg-gray-100 dark:hover:bg-slate-800"
                        aria-label={t('payroll.detail.editPcb')}
                      >
                        <Pencil className="w-4 h-4" aria-hidden="true" />
                      </button>
                    )}
                  </div>
                )}
              </div>
              {canDownloadPayslip && onDownloadPayslip && (
                <div className="no-print pt-1 flex justify-end">
                  <button
                    type="button"
                    onClick={() => onDownloadPayslip(item.employee_id)}
                    disabled={downloadingEmployeeId !== null}
                    className="btn-secondary min-h-9 !py-1 !px-2.5 !text-xs disabled:opacity-50"
                  >
                    {downloadingEmployeeId === item.employee_id ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                    ) : (
                      <Download className="w-3.5 h-3.5" aria-hidden="true" />
                    )}
                    {t('payroll.cols.payslip')}
                  </button>
                </div>
              )}
            </div>
          ))}
        </div>
        )}
      </div>

  );
}
