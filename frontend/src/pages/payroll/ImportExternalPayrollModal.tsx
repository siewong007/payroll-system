import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Download, Loader2, Upload } from 'lucide-react';
import { getPayrollGroups, importExternalPayroll } from '@/api/payroll';
import { downloadCsv, parseCsvRows } from '@/lib/csv';
import { fetchAllEmployees } from '@/lib/employeeFields';
import { monthName } from '@/lib/format';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';
import { useToast } from '@/lib/toast';
import { Modal } from '@/components/ui/Modal';
import { FormField } from '@/components/ui/FormField';
import type { ExternalPayrollItemInput, PayrollSummary } from '@/types';

const CSV_HEADERS = [
  'employee_number',
  'basic_salary',
  'gross_salary',
  'taxable_gross',
  'total_allowances',
  'total_overtime',
  'total_bonus',
  'total_commission',
  'total_claims',
  'epf_employee',
  'epf_employer',
  'socso_employee',
  'socso_employer',
  'eis_employee',
  'eis_employer',
  'lindung_24h_employee',
  'pcb_amount',
  'cp38_amount',
  'zakat_amount',
  'ptptn_amount',
  'tabung_haji_amount',
  'total_other_deductions',
  'total_deductions',
  'net_salary',
  'employer_cost',
];

const MONEY_COLS = CSV_HEADERS.filter((c) => c !== 'employee_number');

export function ImportExternalPayrollModal({
  open,
  onClose,
  onImported,
}: {
  open: boolean;
  onClose: () => void;
  onImported: (run: PayrollSummary) => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const now = new Date();

  const [payrollGroupId, setPayrollGroupId] = useState('');
  const [periodYear, setPeriodYear] = useState(now.getFullYear());
  const [periodMonth, setPeriodMonth] = useState(now.getMonth() + 1);
  const [payDate, setPayDate] = useState('');
  const [sourceSystem, setSourceSystem] = useState('');
  const [reviewNotes, setReviewNotes] = useState('');
  const [notes, setNotes] = useState('');
  const [items, setItems] = useState<ExternalPayrollItemInput[]>([]);
  const [parseError, setParseError] = useState('');

  const { data: groups = [] } = useQuery({
    queryKey: ['payrollGroups'],
    queryFn: getPayrollGroups,
    enabled: open,
  });

  const effectiveGroupId = payrollGroupId || groups[0]?.id || '';

  const loadAllEmployees = async () => {
    const map = new Map<string, string>();
    const all = await fetchAllEmployees();
    for (const emp of all) {
      map.set(emp.employee_number.trim().toLowerCase(), emp.id);
    }
    return map;
  };

  const handleFileChange = async (file: File | null) => {
    if (!file) return;
    setParseError('');
    try {
      const text = await file.text();
      if (file.name.toLowerCase().endsWith('.json')) {
        const parsed = JSON.parse(text);
        const rawItems = Array.isArray(parsed) ? parsed : parsed?.items;
        if (!Array.isArray(rawItems) || rawItems.length === 0) {
          throw new Error('JSON must contain an array of external payroll items');
        }
        setItems(rawItems as ExternalPayrollItemInput[]);
        return;
      }

      const matrix = parseCsvRows(text);
      if (matrix.length < 2) {
        throw new Error('CSV must include a header row and at least one employee row');
      }
      const headers = matrix[0].map((h) => h.trim().toLowerCase());
      const colIndex = (name: string) => headers.indexOf(name);
      const hasNum = colIndex('employee_number') >= 0;
      const hasId = colIndex('employee_id') >= 0;
      if (!hasNum && !hasId) {
        throw new Error('CSV requires an employee_number or employee_id column');
      }

      const empNumberToId = hasNum ? await loadAllEmployees() : new Map<string, string>();

      const parsedItems: ExternalPayrollItemInput[] = matrix.slice(1).map((cells, idx) => {
        const rowNum = idx + 2;
        const cell = (col: string) => {
          const i = colIndex(col);
          return i >= 0 ? (cells[i] ?? '').trim() : '';
        };
        let employeeId = cell('employee_id');
        if (!employeeId) {
          const empNum = cell('employee_number');
          const mapped = empNumberToId.get(empNum.toLowerCase());
          if (!mapped) {
            throw new Error(`Row ${rowNum}: employee_number "${empNum}" not found`);
          }
          employeeId = mapped;
        }
        const values: Record<string, number> = {};
        for (const col of MONEY_COLS) {
          const raw = cell(col);
          if (!raw) {
            values[col] = 0;
            continue;
          }
          const sen = parseRmToSen(raw);
          if (sen === null) {
            throw new Error(`Row ${rowNum}: invalid RM amount for ${col} ("${raw}")`);
          }
          values[col] = sen;
        }
        const taxableRaw = cell('taxable_gross');
        return {
          employee_id: employeeId,
          basic_salary: values.basic_salary,
          gross_salary: values.gross_salary,
          taxable_gross: taxableRaw === '' ? values.gross_salary : values.taxable_gross,
          total_allowances: values.total_allowances,
          total_overtime: values.total_overtime,
          total_bonus: values.total_bonus,
          total_commission: values.total_commission,
          total_claims: values.total_claims,
          epf_employee: values.epf_employee,
          epf_employer: values.epf_employer,
          socso_employee: values.socso_employee,
          socso_employer: values.socso_employer,
          eis_employee: values.eis_employee,
          eis_employer: values.eis_employer,
          lindung_24h_employee: values.lindung_24h_employee,
          pcb_amount: values.pcb_amount,
          cp38_amount: values.cp38_amount,
          zakat_amount: values.zakat_amount,
          ptptn_amount: values.ptptn_amount,
          tabung_haji_amount: values.tabung_haji_amount,
          total_other_deductions: values.total_other_deductions,
          total_deductions: values.total_deductions,
          net_salary: values.net_salary,
          employer_cost: values.employer_cost || undefined,
        };
      });
      setItems(parsedItems);
    } catch (err) {
      setItems([]);
      setParseError(err instanceof Error ? err.message : t('payroll.externalImport.parseError'));
    }
  };

  const totals = useMemo(
    () =>
      items.reduce(
        (acc, item) => ({
          gross: acc.gross + item.gross_salary,
          net: acc.net + item.net_salary,
          pcb: acc.pcb + item.pcb_amount,
        }),
        { gross: 0, net: 0, pcb: 0 },
      ),
    [items],
  );

  const mutation = useMutation({
    mutationFn: () =>
      importExternalPayroll({
        payroll_group_id: effectiveGroupId,
        period_year: periodYear,
        period_month: periodMonth,
        pay_date: payDate || undefined,
        external_source_system: sourceSystem.trim(),
        external_review_notes: reviewNotes.trim() || undefined,
        notes: notes.trim() || undefined,
        items,
      }),
    onSuccess: (run) => {
      toast.success(t('payroll.externalImport.success'));
      onImported(run);
      onClose();
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, t('payroll.externalImport.failed')));
    },
  });

  const canSubmit =
    Boolean(effectiveGroupId) &&
    sourceSystem.trim().length > 0 &&
    items.length > 0 &&
    !parseError &&
    !mutation.isPending;

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!mutation.isPending) onClose();
      }}
      title={t('payroll.externalImport.title')}
      maxWidth="max-w-3xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
          <button
            type="button"
            disabled={mutation.isPending}
            onClick={onClose}
            className="btn-secondary w-full sm:w-auto disabled:opacity-50"
          >
            {t('common.cancel')}
          </button>
          <button
            type="button"
            disabled={!canSubmit}
            onClick={() => mutation.mutate()}
            className="btn-primary w-full sm:w-auto disabled:opacity-50"
          >
            {mutation.isPending ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Upload className="w-4 h-4" aria-hidden="true" />
            )}
            {mutation.isPending ? t('payroll.externalImport.importing') : t('payroll.externalImport.submit')}
          </button>
        </div>
      }
    >
      <div className="space-y-4">
        <p className="text-xs text-[var(--muted-foreground)]">
          {t('payroll.externalImport.description')}
        </p>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <FormField label={t('payroll.columns.group')} required>
            {(aria) => (
              <select
                {...aria}
                value={effectiveGroupId}
                onChange={(e) => setPayrollGroupId(e.target.value)}
                className="form-input"
              >
                {groups.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name}
                  </option>
                ))}
              </select>
            )}
          </FormField>
          <FormField label={t('payroll.externalImport.sourceSystem')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={sourceSystem}
                onChange={(e) => setSourceSystem(e.target.value)}
                placeholder={t('payroll.externalImport.sourceSystemPlaceholder')}
                className="form-input"
              />
            )}
          </FormField>
          <FormField label={t('payroll.process.year')} required>
            {(aria) => (
              <input
                {...aria}
                type="number"
                min={2000}
                max={2200}
                value={periodYear}
                onChange={(e) => setPeriodYear(Number(e.target.value) || now.getFullYear())}
                className="form-input tabular-nums"
              />
            )}
          </FormField>
          <FormField label={t('payroll.process.month')} required>
            {(aria) => (
              <select
                {...aria}
                value={periodMonth}
                onChange={(e) => setPeriodMonth(Number(e.target.value))}
                className="form-input"
              >
                {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map((m) => (
                  <option key={m} value={m}>
                    {monthName(m)}
                  </option>
                ))}
              </select>
            )}
          </FormField>
          <FormField label={t('payroll.externalImport.payDate')}>
            {(aria) => (
              <input
                {...aria}
                type="date"
                value={payDate}
                onChange={(e) => setPayDate(e.target.value)}
                className="form-input tabular-nums"
              />
            )}
          </FormField>
          <FormField label={t('payroll.externalImport.reviewNotes')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={reviewNotes}
                onChange={(e) => setReviewNotes(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>
        </div>
        <FormField label={t('payroll.process.notesLabel')}>
          {(aria) => (
            <input
              {...aria}
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              className="form-input"
            />
          )}
        </FormField>

        <div className="surface-panel bg-[var(--surface-subtle)]/40 p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="form-label mb-0">
              {t('payroll.externalImport.uploadLabel')}
            </span>
            <button
              type="button"
              onClick={() =>
                downloadCsv(
                  `external-payroll-template-${periodYear}-${String(periodMonth).padStart(2, '0')}.csv`,
                  CSV_HEADERS,
                  [
                    [
                      'EMP001',
                      '5000.00',
                      '5000.00',
                      '5000.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '550.00',
                      '600.00',
                      '19.75',
                      '69.00',
                      '7.90',
                      '7.90',
                      '2.50',
                      '150.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '730.15',
                      '4269.85',
                      '5676.90',
                    ],
                  ],
                )
              }
              className="btn-secondary"
            >
              <Download className="w-4 h-4" aria-hidden="true" />
              {t('payroll.openingBalances.downloadTemplate')}
            </button>
          </div>
          <input
            type="file"
            accept=".csv,.json,text/csv,application/json"
            aria-label={t('payroll.externalImport.uploadLabel')}
            onChange={(e) => void handleFileChange(e.target.files?.[0] ?? null)}
            className="block w-full text-sm text-[var(--muted-foreground)] file:mr-3 file:py-2 file:px-3 file:rounded-lg file:border file:border-[var(--border)] file:text-xs file:font-semibold file:bg-[var(--card)] file:text-[var(--foreground)] hover:file:bg-[var(--surface-subtle)]"
          />
          {parseError && (
            <p className="text-xs text-red-600 dark:text-red-400" role="alert">
              {parseError}
            </p>
          )}
          {items.length > 0 && (
            <p className="text-xs font-medium text-emerald-700 dark:text-emerald-300 tabular-nums">
              {t('payroll.externalImport.previewTotals', {
                count: items.length,
                gross: formatMYR(totals.gross),
                net: formatMYR(totals.net),
                pcb: formatMYR(totals.pcb),
              })}
            </p>
          )}
        </div>
      </div>
    </Modal>
  );
}
