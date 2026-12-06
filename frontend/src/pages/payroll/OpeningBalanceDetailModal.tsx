import { useTranslation } from 'react-i18next';
import { useQuery } from '@tanstack/react-query';
import { AlertTriangle } from 'lucide-react';
import { getOpeningBalanceBatch } from '@/api/payroll';
import { formatMYR, getErrorMessage } from '@/lib/utils';
import { formatDate, formatNumber } from '@/lib/format';
import { Modal } from '@/components/ui/Modal';
import { EmptyState } from '@/components/ui/EmptyState';
import { CopyButton } from '@/components/ui/CopyButton';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { Skeleton } from '@/components/ui/Skeleton';
import type { EmployeeOpeningBalanceView } from '@/types';

const rowColumns = (t: (key: string) => string): Column<EmployeeOpeningBalanceView>[] => [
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
    key: 'months',
    header: t('payroll.openingBalances.cols.months'),
    align: 'center',
    sortValue: (r) => r.months_worked,
    render: (r) => <span className="tabular-nums">{formatNumber(r.months_worked)}</span>,
  },
  {
    key: 'gross',
    header: t('payroll.openingBalances.cols.grossYtd'),
    align: 'right',
    sortValue: (r) => r.gross_ytd,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.gross_ytd)}</span>,
  },
  {
    key: 'taxable',
    hideOnMobile: true,
    header: t('payroll.openingBalances.cols.taxableGrossYtd'),
    align: 'right',
    sortValue: (r) => r.taxable_gross_ytd,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.taxable_gross_ytd)}</span>,
  },
  {
    key: 'epf_ee',
    hideOnMobile: true,
    header: t('payroll.openingBalances.cols.epfEeYtd'),
    align: 'right',
    sortValue: (r) => r.epf_employee_ytd,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.epf_employee_ytd)}</span>,
  },
  {
    key: 'pcb',
    header: t('payroll.openingBalances.cols.pcbYtd'),
    align: 'right',
    sortValue: (r) => r.pcb_ytd,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{formatMYR(r.pcb_ytd)}</span>,
  },
  {
    key: 'net',
    header: t('payroll.openingBalances.cols.netYtd'),
    align: 'right',
    sortValue: (r) => r.net_ytd,
    render: (r) => (
      <span className="font-semibold tabular-nums whitespace-nowrap text-[var(--foreground)]">
        {formatMYR(r.net_ytd)}
      </span>
    ),
  },
];

export function OpeningBalanceDetailModal({
  batchId,
  onClose,
}: {
  batchId: string | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();

  const { data, isLoading, isError, error, refetch } = useQuery({
    queryKey: ['openingBalanceBatch', batchId],
    queryFn: () => getOpeningBalanceBatch(batchId!),
    enabled: Boolean(batchId),
  });

  const batch = data?.batch;

  const controlItems = batch
    ? [
        { label: t('payroll.openingBalances.controls.gross'), value: formatMYR(batch.control_total_gross) },
        { label: t('payroll.openingBalances.controls.taxableGross'), value: formatMYR(batch.control_total_taxable_gross) },
        { label: t('payroll.openingBalances.controls.pcb'), value: formatMYR(batch.control_total_pcb) },
        { label: t('payroll.openingBalances.controls.epfEe'), value: formatMYR(batch.control_total_epf_employee) },
        { label: t('payroll.openingBalances.controls.epfEr'), value: formatMYR(batch.control_total_epf_employer) },
        { label: t('payroll.openingBalances.controls.socsoEe'), value: formatMYR(batch.control_total_socso_employee) },
        { label: t('payroll.openingBalances.controls.socsoEr'), value: formatMYR(batch.control_total_socso_employer) },
        { label: t('payroll.openingBalances.controls.eisEe'), value: formatMYR(batch.control_total_eis_employee) },
        { label: t('payroll.openingBalances.controls.eisEr'), value: formatMYR(batch.control_total_eis_employer) },
        { label: t('payroll.openingBalances.controls.lindung24h'), value: formatMYR(batch.control_total_lindung_24h_employee) },
        { label: t('payroll.openingBalances.controls.cp38'), value: formatMYR(batch.control_total_cp38) },
        { label: t('payroll.openingBalances.controls.zakat'), value: formatMYR(batch.control_total_zakat) },
      ]
    : [];

  return (
    <Modal
      open={batchId !== null}
      onClose={onClose}
      title={
        batch
          ? t('payroll.openingBalances.detailTitle', {
              year: batch.tax_year,
              month: batch.as_of_month,
            })
          : t('payroll.openingBalances.detailLoadingTitle')
      }
      maxWidth="max-w-5xl"
      footer={
        <div className="flex justify-end">
          <button type="button" onClick={onClose} className="btn-secondary w-full sm:w-auto">
            {t('common.close')}
          </button>
        </div>
      }
    >
      {isLoading ? (
        <div className="space-y-3 py-4" role="status" aria-label={t('common.loading')}>
          <Skeleton className="h-16 w-full rounded-xl" />
          <Skeleton className="h-40 w-full rounded-xl" />
        </div>
      ) : isError ? (
        <EmptyState
          icon={AlertTriangle}
          title={t('payroll.openingBalances.detailLoadFailed')}
          description={getErrorMessage(error, t('payroll.openingBalances.detailLoadFailed'))}
          action={
            <button type="button" onClick={() => void refetch()} className="btn-primary">
              {t('common.retry')}
            </button>
          }
        />
      ) : data && batch ? (
        <div className="space-y-5">
          <div className="surface-panel grid grid-cols-1 sm:grid-cols-3 gap-3 bg-[var(--surface-subtle)]/60 p-4 text-xs">
            <div>
              <span className="text-[var(--muted-foreground)] block">{t('payroll.openingBalances.sourceSystem')}</span>
              <span className="font-semibold text-[var(--foreground)]">{batch.source_system}</span>
            </div>
            <div>
              <span className="text-[var(--muted-foreground)] block">{t('payroll.openingBalances.importedAt')}</span>
              <span className="font-medium text-[var(--foreground)] tabular-nums">{formatDate(batch.imported_at)}</span>
            </div>
            <div>
              <span className="text-[var(--muted-foreground)] block">{t('payroll.openingBalances.sourceSha')}</span>
              <div className="inline-flex items-center gap-1 max-w-full">
                <code className="font-mono text-[var(--foreground)]/90 truncate max-w-[18ch]">
                  {batch.source_sha256}
                </code>
                <CopyButton value={batch.source_sha256} label={t('payroll.openingBalances.sourceSha')} />
              </div>
            </div>
            {batch.reconciliation_notes && (
              <div className="sm:col-span-3 pt-2 border-t border-[var(--border)]">
                <span className="text-[var(--muted-foreground)] block">{t('payroll.openingBalances.reconciliationNotes')}</span>
                <span className="text-[var(--foreground)]/90">{batch.reconciliation_notes}</span>
              </div>
            )}
          </div>

          <div>
            <h3 className="text-xs font-bold uppercase tracking-wider text-[var(--muted-foreground)] mb-2">
              {t('payroll.openingBalances.controlTotalsHeading')}
            </h3>
            <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2.5">
              {controlItems.map((item) => (
                <div
                  key={item.label}
                  className="kpi-card !p-3"
                >
                  <span className="text-[11px] text-[var(--muted-foreground)] block">{item.label}</span>
                  <span className="text-sm font-semibold tabular-nums text-[var(--foreground)]">
                    {item.value}
                  </span>
                </div>
              ))}
            </div>
          </div>

          <DataTable
            columns={rowColumns(t)}
            data={data.rows}
            perPage={15}
            emptyMessage={t('common.noData')}
            rowKey={(r) => r.id}
          />
        </div>
      ) : null}
    </Modal>
  );
}
