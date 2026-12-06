import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertTriangle, Download, FileText, Loader2, X } from 'lucide-react';
import { downloadCp8dExport, downloadFormEPdf } from '@/api/reports';
import { formatMYR, formatNumber } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';
import { useToast } from '@/lib/toast';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { Skeleton } from '@/components/ui/Skeleton';
import type { FormERow, FormESummary } from '@/types';

const formEColumns = (t: (key: string) => string): Column<FormERow>[] => [
  {
    key: 'employee',
    header: t('common.employee'),
    primary: true,
    sortValue: (r) => r.employee_name,
    render: (r) => (
      <div>
        <div className="font-semibold text-[var(--foreground)]">{r.employee_name}</div>
        <div className="text-xs text-[var(--muted-foreground)]">{r.employee_number}</div>
      </div>
    ),
  },
  {
    key: 'tin',
    hideOnMobile: true,
    header: t('employees.fields.tin'),
    sortValue: (r) => r.tax_identification_number ?? '',
    render: (r) => <span className="tabular-nums">{r.tax_identification_number || '—'}</span>,
  },
  {
    key: 'months',
    header: t('reports.cols.months'),
    align: 'center',
    sortValue: (r) => r.months_worked,
    render: (r) => <span className="tabular-nums">{formatNumber(r.months_worked)}</span>,
  },
  {
    key: 'gross',
    header: t('reports.cols.ytdGross'),
    align: 'right',
    sortValue: (r) => r.gross_remuneration,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.gross_remuneration)}</span>,
  },
  {
    key: 'epf',
    hideOnMobile: true,
    header: t('reports.cols.epfEe'),
    align: 'right',
    sortValue: (r) => r.epf_employee,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.epf_employee)}</span>,
  },
  {
    key: 'pcb',
    header: t('reports.cols.pcb'),
    align: 'right',
    sortValue: (r) => r.pcb_amount,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.pcb_amount)}</span>,
  },
  {
    key: 'cp38',
    hideOnMobile: true,
    header: t('reports.cols.cp38'),
    align: 'right',
    sortValue: (r) => r.cp38_amount,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.cp38_amount)}</span>,
  },
  {
    key: 'zakat',
    hideOnMobile: true,
    header: t('reports.cols.zakat'),
    align: 'right',
    sortValue: (r) => r.zakat_amount,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.zakat_amount)}</span>,
  },
];

export function FormETab({
  data,
  isLoading,
  isError,
  error,
  onRetry,
  year,
}: {
  data: FormESummary | undefined;
  isLoading: boolean;
  isError?: boolean;
  error?: unknown;
  onRetry?: () => void;
  year: number;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const [search, setSearch] = useState('');
  const [cp8dFormat, setCp8dFormat] = useState<'epraisi' | 'csv'>('epraisi');
  const [downloadingCp8d, setDownloadingCp8d] = useState(false);
  const [downloadingFormEPdf, setDownloadingFormEPdf] = useState(false);

  const filtered = useMemo(() => {
    const rows = data?.rows ?? [];
    if (!search.trim()) return rows;
    const q = search.toLowerCase();
    return rows.filter(
      (r) =>
        r.employee_name.toLowerCase().includes(q) ||
        r.employee_number.toLowerCase().includes(q) ||
        (r.tax_identification_number || '').toLowerCase().includes(q),
    );
  }, [data?.rows, search]);

  const handleDownloadCp8d = async () => {
    setDownloadingCp8d(true);
    try {
      await downloadCp8dExport(year, cp8dFormat);
    } catch (err) {
      toast.error(getErrorMessage(err, t('reports.downloadFailed')));
    } finally {
      setDownloadingCp8d(false);
    }
  };

  const handleDownloadFormEPdf = async () => {
    setDownloadingFormEPdf(true);
    try {
      await downloadFormEPdf(year);
    } catch (err) {
      toast.error(getErrorMessage(err, t('reports.downloadFailed')));
    } finally {
      setDownloadingFormEPdf(false);
    }
  };

  if (isLoading) {
    return (
      <div role="status" aria-busy="true" aria-label={t('common.loading')} className="space-y-3">
        {[0, 1, 2].map((i) => (
          <Skeleton key={i} className="h-20 w-full rounded-xl" />
        ))}
      </div>
    );
  }

  if (isError) {
    return (
      <div className="card">
        <EmptyState
          icon={AlertTriangle}
          title={t('reports.loadFailed')}
          description={getErrorMessage(error, t('reports.loadFailed'))}
          action={
            onRetry ? (
              <button type="button" onClick={onRetry} className="btn-primary">
                {t('common.retry')}
              </button>
            ) : undefined
          }
        />
      </div>
    );
  }

  if (!data || data.rows.length === 0) {
    return (
      <div className="card">
        <EmptyState icon={FileText} title={t('reports.noPayrollData', { year })} />
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <h2 className="section-title">
            {t('reports.formETitle', { year })}
          </h2>
          <p className="text-xs text-[var(--muted-foreground)]">
            {[
              data.employer_name,
              data.employer_tax_number ? `E ${data.employer_tax_number}` : null,
              data.employer_registration_number,
            ]
              .filter(Boolean)
              .join(' · ')}
          </p>
        </div>
        <div className="no-print flex flex-wrap items-center gap-2">
          <div className="relative flex-1 min-w-0 sm:w-56">
            <input
              type="text"
              placeholder={t('reports.searchEmployee')}
              aria-label={t('reports.searchEmployee')}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              className="form-input pr-10"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch('')}
                aria-label={t('common.clear')}
                className="absolute right-0.5 top-1/2 -translate-y-1/2 min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center rounded-md text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            )}
          </div>
          <select
            value={cp8dFormat}
            onChange={(e) => setCp8dFormat(e.target.value as 'epraisi' | 'csv')}
            aria-label={t('reports.cp8dFormatLabel')}
            className="form-input !w-auto"
          >
            <option value="epraisi">{t('reports.exportFormats.epraisi')}</option>
            <option value="csv">{t('reports.exportFormats.csv')}</option>
          </select>
          <button
            type="button"
            disabled={downloadingCp8d}
            onClick={() => void handleDownloadCp8d()}
            className="btn-primary disabled:opacity-50"
          >
            {downloadingCp8d ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Download className="w-4 h-4" aria-hidden="true" />
            )}
            {t('reports.downloadCp8d')}
          </button>
          <button
            type="button"
            disabled={downloadingFormEPdf}
            onClick={() => void handleDownloadFormEPdf()}
            className="btn-secondary disabled:opacity-50"
          >
            {downloadingFormEPdf ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Download className="w-4 h-4" aria-hidden="true" />
            )}
            {t('reports.downloadFormEPdf')}
          </button>
        </div>
      </div>

      <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-3">
        <div className="kpi-card !p-3">
          <span className="text-xs text-[var(--muted-foreground)] block">{t('reports.cols.employees')}</span>
          <span className="text-base font-bold tabular-nums text-[var(--foreground)]">{formatNumber(data.total_employees)}</span>
        </div>
        <div className="kpi-card !p-3">
          <span className="text-xs text-[var(--muted-foreground)] block">{t('reports.cols.ytdGross')}</span>
          <span className="text-base font-bold tabular-nums text-[var(--foreground)]">{formatMYR(data.total_gross_remuneration)}</span>
        </div>
        <div className="kpi-card !p-3">
          <span className="text-xs text-[var(--muted-foreground)] block">{t('reports.cols.epfEe')}</span>
          <span className="text-base font-bold tabular-nums text-[var(--foreground)]">{formatMYR(data.total_epf_employee)}</span>
        </div>
        <div className="kpi-card !p-3">
          <span className="text-xs text-[var(--muted-foreground)] block">{t('reports.cols.pcb')}</span>
          <span className="text-base font-bold tabular-nums text-[var(--foreground)]">{formatMYR(data.total_pcb)}</span>
        </div>
        <div className="kpi-card !p-3">
          <span className="text-xs text-[var(--muted-foreground)] block">{t('reports.cols.cp38')}</span>
          <span className="text-base font-bold tabular-nums text-[var(--foreground)]">{formatMYR(data.total_cp38)}</span>
        </div>
        <div className="kpi-card !p-3">
          <span className="text-xs text-[var(--muted-foreground)] block">{t('reports.cols.zakat')}</span>
          <span className="text-base font-bold tabular-nums text-[var(--foreground)]">{formatMYR(data.total_zakat)}</span>
        </div>
      </div>

      <DataTable
        columns={formEColumns(t)}
        data={filtered}
        perPage={15}
        emptyMessage={t('reports.noMatchingEmployees')}
        rowKey={(r) => r.employee_id}
      />
    </div>
  );
}
