import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation } from '@tanstack/react-query';
import { Download, Loader2, Upload } from 'lucide-react';
import { importOpeningBalanceBatch } from '@/api/payroll';
import { downloadCsv, parseCsvRows } from '@/lib/csv';
import { monthName } from '@/lib/format';
import { formatMYR, getErrorMessage, parseRmToSen } from '@/lib/utils';
import { useToast } from '@/lib/toast';
import { Modal } from '@/components/ui/Modal';
import { FormField } from '@/components/ui/FormField';
import type { ImportOpeningBalanceRowInput, OpeningControlTotals } from '@/types';

const CSV_HEADERS = [
  'employee_number',
  'months_worked',
  'basic_ytd',
  'allowances_ytd',
  'bonus_ytd',
  'commission_ytd',
  'overtime_ytd',
  'unpaid_leave_ytd',
  'non_taxable_ytd',
  'gross_ytd',
  'taxable_gross_ytd',
  'epf_employee_ytd',
  'epf_employer_ytd',
  'socso_employee_ytd',
  'socso_employer_ytd',
  'eis_employee_ytd',
  'eis_employer_ytd',
  'lindung_24h_employee_ytd',
  'pcb_ytd',
  'cp38_ytd',
  'zakat_ytd',
  'net_ytd',
  'tp1_relief_ytd',
  'source_reference',
];

const MONEY_FIELDS = [
  'basic_ytd',
  'allowances_ytd',
  'bonus_ytd',
  'commission_ytd',
  'overtime_ytd',
  'unpaid_leave_ytd',
  'non_taxable_ytd',
  'gross_ytd',
  'taxable_gross_ytd',
  'epf_employee_ytd',
  'epf_employer_ytd',
  'socso_employee_ytd',
  'socso_employer_ytd',
  'eis_employee_ytd',
  'eis_employer_ytd',
  'lindung_24h_employee_ytd',
  'pcb_ytd',
  'cp38_ytd',
  'zakat_ytd',
  'net_ytd',
  'tp1_relief_ytd',
] as const;

function computeControlTotals(rows: ImportOpeningBalanceRowInput[]): OpeningControlTotals {
  return rows.reduce<OpeningControlTotals>(
    (acc, r) => ({
      gross: acc.gross + (r.gross_ytd || 0),
      taxable_gross: acc.taxable_gross + (r.taxable_gross_ytd || 0),
      pcb: acc.pcb + (r.pcb_ytd || 0),
      epf_employee: acc.epf_employee + (r.epf_employee_ytd || 0),
      epf_employer: (acc.epf_employer ?? 0) + (r.epf_employer_ytd ?? 0),
      socso_employee: acc.socso_employee + (r.socso_employee_ytd || 0),
      socso_employer: (acc.socso_employer ?? 0) + (r.socso_employer_ytd ?? 0),
      eis_employee: acc.eis_employee + (r.eis_employee_ytd || 0),
      eis_employer: (acc.eis_employer ?? 0) + (r.eis_employer_ytd ?? 0),
      lindung_24h_employee: (acc.lindung_24h_employee ?? 0) + (r.lindung_24h_employee_ytd ?? 0),
      cp38: (acc.cp38 ?? 0) + (r.cp38_ytd ?? 0),
      zakat: (acc.zakat ?? 0) + (r.zakat_ytd ?? 0),
    }),
    {
      gross: 0,
      taxable_gross: 0,
      pcb: 0,
      epf_employee: 0,
      epf_employer: 0,
      socso_employee: 0,
      socso_employer: 0,
      eis_employee: 0,
      eis_employer: 0,
      lindung_24h_employee: 0,
      cp38: 0,
      zakat: 0,
    },
  );
}

function senToRmInput(sen: number | undefined): string {
  return ((sen ?? 0) / 100).toFixed(2);
}

function parseOpeningCsv(text: string): ImportOpeningBalanceRowInput[] {
  const matrix = parseCsvRows(text);
  if (matrix.length < 2) {
    throw new Error('CSV must include a header row and at least one employee row');
  }
  const headers = matrix[0].map((h) => h.trim().toLowerCase());
  const indexOf = (col: string) => headers.indexOf(col);
  if (indexOf('employee_number') === -1 && indexOf('employee_id') === -1) {
    throw new Error('CSV requires an employee_number or employee_id column');
  }

  return matrix.slice(1).map((cells, rowIdx) => {
    const getCell = (col: string) => {
      const idx = indexOf(col);
      return idx >= 0 ? (cells[idx] ?? '').trim() : '';
    };
    const rowNum = rowIdx + 2;
    const monthsRaw = getCell('months_worked') || '11';
    const months = Number.parseInt(monthsRaw, 10);
    if (!Number.isInteger(months) || months < 0 || months > 11) {
      throw new Error(`Row ${rowNum}: months_worked must be between 0 and 11`);
    }
    const row: ImportOpeningBalanceRowInput = {
      employee_id: getCell('employee_id') || undefined,
      employee_number: getCell('employee_number') || undefined,
      months_worked: months,
      gross_ytd: 0,
      taxable_gross_ytd: 0,
      epf_employee_ytd: 0,
      socso_employee_ytd: 0,
      eis_employee_ytd: 0,
      pcb_ytd: 0,
      net_ytd: 0,
      source_reference: getCell('source_reference') || undefined,
    };
    for (const field of MONEY_FIELDS) {
      const raw = getCell(field);
      if (!raw) {
        row[field] = 0;
        continue;
      }
      const parsed = parseRmToSen(raw);
      if (parsed === null) {
        throw new Error(`Row ${rowNum}: invalid RM amount for ${field} ("${raw}")`);
      }
      row[field] = parsed;
    }
    return row;
  });
}

export function OpeningBalanceImportModal({
  open,
  defaultTaxYear,
  onClose,
  onImported,
}: {
  open: boolean;
  defaultTaxYear: number;
  onClose: () => void;
  onImported: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();

  const [taxYear, setTaxYear] = useState(defaultTaxYear);
  const [asOfMonth, setAsOfMonth] = useState(11);

  useEffect(() => {
    if (open) {
      setTaxYear(defaultTaxYear);
    }
  }, [open, defaultTaxYear]);
  const [sourceSystem, setSourceSystem] = useState('');
  const [sourceFilename, setSourceFilename] = useState<string | undefined>(undefined);
  const [notes, setNotes] = useState('');
  const [inputMode, setInputMode] = useState<'csv' | 'json'>('csv');
  const [jsonText, setJsonText] = useState('');
  const [parsedRows, setParsedRows] = useState<ImportOpeningBalanceRowInput[]>([]);
  const [parseError, setParseError] = useState('');
  const [controlEdits, setControlEdits] = useState<Record<keyof OpeningControlTotals, string> | null>(null);

  const computedControls = useMemo(() => computeControlTotals(parsedRows), [parsedRows]);

  const activeControls = useMemo<Record<keyof OpeningControlTotals, string>>(() => {
    if (controlEdits) return controlEdits;
    return {
      gross: senToRmInput(computedControls.gross),
      taxable_gross: senToRmInput(computedControls.taxable_gross),
      pcb: senToRmInput(computedControls.pcb),
      epf_employee: senToRmInput(computedControls.epf_employee),
      epf_employer: senToRmInput(computedControls.epf_employer),
      socso_employee: senToRmInput(computedControls.socso_employee),
      socso_employer: senToRmInput(computedControls.socso_employer),
      eis_employee: senToRmInput(computedControls.eis_employee),
      eis_employer: senToRmInput(computedControls.eis_employer),
      lindung_24h_employee: senToRmInput(computedControls.lindung_24h_employee),
      cp38: senToRmInput(computedControls.cp38),
      zakat: senToRmInput(computedControls.zakat),
    };
  }, [computedControls, controlEdits]);

  const applyParsedRows = (rows: ImportOpeningBalanceRowInput[]) => {
    setParsedRows(rows);
    setControlEdits(null);
    setParseError('');
  };

  const handleFileChange = async (file: File | null) => {
    if (!file) return;
    setSourceFilename(file.name);
    const content = await file.text();
    try {
      if (file.name.toLowerCase().endsWith('.json') || inputMode === 'json') {
        const parsed = JSON.parse(content);
        const rows = Array.isArray(parsed) ? parsed : parsed?.rows;
        if (!Array.isArray(rows) || rows.length === 0) {
          throw new Error('JSON must be an array of rows or an object with a non-empty rows array');
        }
        setJsonText(JSON.stringify(rows, null, 2));
        applyParsedRows(rows as ImportOpeningBalanceRowInput[]);
      } else {
        applyParsedRows(parseOpeningCsv(content));
      }
    } catch (err) {
      setParsedRows([]);
      setParseError(err instanceof Error ? err.message : t('payroll.openingBalances.importParseError'));
    }
  };

  const handleParseJsonPaste = () => {
    try {
      const parsed = JSON.parse(jsonText);
      const rows = Array.isArray(parsed) ? parsed : parsed?.rows;
      if (!Array.isArray(rows) || rows.length === 0) {
        throw new Error('JSON must be a non-empty array of employee opening balance rows');
      }
      applyParsedRows(rows as ImportOpeningBalanceRowInput[]);
    } catch (err) {
      setParsedRows([]);
      setParseError(err instanceof Error ? err.message : t('payroll.openingBalances.importParseError'));
    }
  };

  const mutation = useMutation({
    mutationFn: () => {
      const parseCtrl = (key: keyof OpeningControlTotals) => {
        const sen = parseRmToSen(activeControls[key]);
        if (sen === null) {
          throw new Error(`Invalid RM control total for ${key}`);
        }
        return sen;
      };
      return importOpeningBalanceBatch({
        tax_year: taxYear,
        as_of_month: asOfMonth,
        source_system: sourceSystem.trim(),
        source_filename: sourceFilename,
        notes: notes.trim() || undefined,
        control_totals: {
          gross: parseCtrl('gross'),
          taxable_gross: parseCtrl('taxable_gross'),
          pcb: parseCtrl('pcb'),
          epf_employee: parseCtrl('epf_employee'),
          epf_employer: parseCtrl('epf_employer'),
          socso_employee: parseCtrl('socso_employee'),
          socso_employer: parseCtrl('socso_employer'),
          eis_employee: parseCtrl('eis_employee'),
          eis_employer: parseCtrl('eis_employer'),
          lindung_24h_employee: parseCtrl('lindung_24h_employee'),
          cp38: parseCtrl('cp38'),
          zakat: parseCtrl('zakat'),
        },
        rows: parsedRows,
      });
    },
    onSuccess: () => {
      toast.success(t('payroll.openingBalances.importSuccess'));
      onImported();
      onClose();
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, t('payroll.openingBalances.importFailed')));
    },
  });

  const canSubmit =
    sourceSystem.trim().length > 0 &&
    parsedRows.length > 0 &&
    !parseError &&
    !mutation.isPending;

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={t('payroll.openingBalances.importTitle')}
      maxWidth="max-w-4xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
          <button type="button" onClick={onClose} className="btn-secondary min-h-11">
            {t('common.cancel')}
          </button>
          <button
            type="button"
            disabled={!canSubmit}
            onClick={() => mutation.mutate()}
            className="btn-primary min-h-11 disabled:opacity-50"
          >
            {mutation.isPending ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Upload className="w-4 h-4" aria-hidden="true" />
            )}
            {mutation.isPending
              ? t('payroll.openingBalances.importing')
              : t('payroll.openingBalances.importSubmit')}
          </button>
        </div>
      }
    >
      <div className="space-y-5">
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <FormField label={t('payroll.openingBalances.taxYear')} required>
            {(aria) => (
              <input
                {...aria}
                type="number"
                min={2000}
                max={2200}
                value={taxYear}
                onChange={(e) => setTaxYear(Number(e.target.value) || defaultTaxYear)}
                className="form-input tabular-nums"
              />
            )}
          </FormField>
          <FormField label={t('payroll.openingBalances.asOfMonth')} required>
            {(aria) => (
              <select
                {...aria}
                value={asOfMonth}
                onChange={(e) => setAsOfMonth(Number(e.target.value))}
                className="form-input"
              >
                {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map((m) => (
                  <option key={m} value={m}>
                    {monthName(m)}
                  </option>
                ))}
              </select>
            )}
          </FormField>
          <FormField label={t('payroll.openingBalances.sourceSystem')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={sourceSystem}
                onChange={(e) => setSourceSystem(e.target.value)}
                placeholder={t('payroll.openingBalances.sourceSystemPlaceholder')}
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

        <div className="rounded-xl border border-gray-200 dark:border-slate-800 p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => setInputMode('csv')}
                className={`px-3 py-1.5 rounded-lg text-xs font-medium min-h-9 ${
                  inputMode === 'csv'
                    ? 'bg-[var(--accent-1)] text-white'
                    : 'bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300'
                }`}
              >
                CSV
              </button>
              <button
                type="button"
                onClick={() => setInputMode('json')}
                className={`px-3 py-1.5 rounded-lg text-xs font-medium min-h-9 ${
                  inputMode === 'json'
                    ? 'bg-[var(--accent-1)] text-white'
                    : 'bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300'
                }`}
              >
                JSON
              </button>
            </div>
            <button
              type="button"
              onClick={() =>
                downloadCsv(
                  `opening-balances-template-${taxYear}.csv`,
                  CSV_HEADERS,
                  [
                    [
                      'EMP001',
                      '11',
                      '55000.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '0.00',
                      '55000.00',
                      '55000.00',
                      '6050.00',
                      '6600.00',
                      '217.25',
                      '759.00',
                      '86.90',
                      '86.90',
                      '15.00',
                      '1650.00',
                      '0.00',
                      '0.00',
                      '46980.85',
                      '1200.00',
                      'YTD-2026-11',
                    ],
                  ],
                )
              }
              className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs"
            >
              <Download className="w-3.5 h-3.5" aria-hidden="true" />
              {t('payroll.openingBalances.downloadTemplate')}
            </button>
          </div>

          <label className="block">
            <span className="text-xs font-medium text-gray-600 dark:text-slate-300 block mb-1">
              {t('payroll.openingBalances.uploadFileLabel')}
            </span>
            <input
              type="file"
              accept=".csv,.json,text/csv,application/json"
              onChange={(e) => void handleFileChange(e.target.files?.[0] ?? null)}
              className="block w-full text-sm text-gray-600 dark:text-slate-300 file:mr-3 file:py-2 file:px-3 file:rounded-lg file:border-0 file:text-xs file:font-semibold file:bg-gray-100 dark:file:bg-slate-800 file:text-gray-700 dark:file:text-slate-200"
            />
          </label>

          {inputMode === 'json' && (
            <div className="space-y-2">
              <textarea
                rows={5}
                value={jsonText}
                onChange={(e) => setJsonText(e.target.value)}
                placeholder='[{"employee_number":"EMP001","months_worked":11,"gross_ytd":5500000,"taxable_gross_ytd":5500000,"epf_employee_ytd":605000,"socso_employee_ytd":21725,"eis_employee_ytd":8690,"pcb_ytd":165000,"net_ytd":4698085}]' // i18n-ok: JSON schema example payload
                className="form-input font-mono text-xs"
              />
              <button
                type="button"
                onClick={handleParseJsonPaste}
                className="btn-secondary min-h-9 !py-1.5 !px-3 !text-xs"
              >
                {t('payroll.openingBalances.parseJson')}
              </button>
            </div>
          )}

          {parseError && (
            <p className="text-xs text-red-600 dark:text-red-400" role="alert">
              {parseError}
            </p>
          )}
          {parsedRows.length > 0 && (
            <p className="text-xs font-medium text-emerald-700 dark:text-emerald-300">
              {t('payroll.openingBalances.rowsReady', {
                count: parsedRows.length,
                gross: formatMYR(computedControls.gross),
              })}
            </p>
          )}
        </div>

        {parsedRows.length > 0 && (
          <div className="space-y-2">
            <h3 className="text-xs font-bold uppercase tracking-wider text-gray-500 dark:text-slate-400">
              {t('payroll.openingBalances.controlTotalsHeading')}
            </h3>
            <p className="text-xs text-gray-500 dark:text-slate-400">
              {t('payroll.openingBalances.controlTotalsHint')}
            </p>
            <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2.5">
              {(
                [
                  ['gross', t('payroll.openingBalances.controls.gross')],
                  ['taxable_gross', t('payroll.openingBalances.controls.taxableGross')],
                  ['pcb', t('payroll.openingBalances.controls.pcb')],
                  ['epf_employee', t('payroll.openingBalances.controls.epfEe')],
                  ['epf_employer', t('payroll.openingBalances.controls.epfEr')],
                  ['socso_employee', t('payroll.openingBalances.controls.socsoEe')],
                  ['socso_employer', t('payroll.openingBalances.controls.socsoEr')],
                  ['eis_employee', t('payroll.openingBalances.controls.eisEe')],
                  ['eis_employer', t('payroll.openingBalances.controls.eisEr')],
                  ['lindung_24h_employee', t('payroll.openingBalances.controls.lindung24h')],
                  ['cp38', t('payroll.openingBalances.controls.cp38')],
                  ['zakat', t('payroll.openingBalances.controls.zakat')],
                ] as [keyof OpeningControlTotals, string][]
              ).map(([key, label]) => (
                <FormField key={key} label={`${label} (RM)` /* i18n-ok: ISO/local currency code suffix appended to translated label */}>
                  {(aria) => (
                    <input
                      {...aria}
                      type="text"
                      inputMode="decimal"
                      value={activeControls[key]}
                      onChange={(e) =>
                        setControlEdits({
                          ...activeControls,
                          [key]: e.target.value,
                        })
                      }
                      className="form-input text-xs tabular-nums"
                    />
                  )}
                </FormField>
              ))}
            </div>
          </div>
        )}
      </div>
    </Modal>
  );
}
