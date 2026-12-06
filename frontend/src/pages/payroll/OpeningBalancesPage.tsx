import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, CheckCircle2, Eye, FileSpreadsheet, ShieldCheck, Trash2, Upload } from 'lucide-react';
import {
  discardOpeningBalanceBatch,
  listOpeningBalanceBatches,
  reconcileOpeningBalanceBatch,
} from '@/api/payroll';
import { useAuth } from '@/context/AuthContext';
import { useConfirm } from '@/lib/confirm';
import { usePermissions } from '@/hooks/usePermissions';
import { usePrompt } from '@/lib/prompt';
import { useToast } from '@/lib/toast';
import { formatMYR, getErrorMessage } from '@/lib/utils';
import { formatDate, formatNumber, monthName } from '@/lib/format';
import { CopyButton } from '@/components/ui/CopyButton';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import type { OpeningBalanceBatch } from '@/types';
import { OpeningBalanceDetailModal } from './OpeningBalanceDetailModal';
import { OpeningBalanceImportModal } from './OpeningBalanceImportModal';

const STATUS_BADGE: Record<string, string> = {
  draft: 'badge badge-warning',
  reconciled: 'badge badge-success',
  superseded: 'badge badge-neutral',
};

export function OpeningBalancesPage() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const { can } = usePermissions();
  const confirmDialog = useConfirm();
  const promptDialog = usePrompt();
  const toast = useToast();
  const queryClient = useQueryClient();

  const canImport = can('manage_payroll_draft');
  const canReconcile = can('approve_payroll');

  const [taxYear, setTaxYear] = useState<number>(() => new Date().getFullYear());
  const [selectedBatchId, setSelectedBatchId] = useState<string | null>(null);
  const [showImport, setShowImport] = useState(false);

  const { data: batches = [], isLoading, isError, error, refetch } = useQuery({
    queryKey: ['openingBalances', taxYear],
    queryFn: () => listOpeningBalanceBatches(taxYear),
  });

  const reconcileMutation = useMutation({
    mutationFn: ({ id, notes }: { id: string; notes?: string }) =>
      reconcileOpeningBalanceBatch(id, notes),
    onSuccess: async () => {
      toast.success(t('payroll.openingBalances.reconcileSuccess'));
      await queryClient.invalidateQueries({ queryKey: ['openingBalances'] });
      await queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, t('payroll.openingBalances.reconcileFailed')));
    },
  });

  const discardMutation = useMutation({
    mutationFn: (id: string) => discardOpeningBalanceBatch(id),
    onSuccess: async () => {
      toast.success(t('payroll.openingBalances.discardSuccess'));
      await queryClient.invalidateQueries({ queryKey: ['openingBalances'] });
      await queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, t('payroll.openingBalances.discardFailed')));
    },
  });

  const handleReconcile = async (batch: OpeningBalanceBatch) => {
    const notes = await promptDialog({
      title: t('payroll.openingBalances.reconcileTitle'),
      description: t('payroll.openingBalances.reconcilePrompt', {
        year: batch.tax_year,
        month: monthName(batch.as_of_month),
        count: batch.employee_count,
      }),
      confirmLabel: t('payroll.openingBalances.reconcileAction'),
      required: false,
      variant: 'primary',
    });
    if (notes !== null) {
      reconcileMutation.mutate({ id: batch.id, notes: notes.trim() || undefined });
    }
  };

  const handleDiscard = async (batch: OpeningBalanceBatch) => {
    const ok = await confirmDialog({
      title: t('payroll.openingBalances.discardTitle'),
      description: t('payroll.openingBalances.discardConfirm', {
        year: batch.tax_year,
        month: monthName(batch.as_of_month),
        count: batch.employee_count,
      }),
      confirmLabel: t('payroll.openingBalances.discardAction'),
      variant: 'danger',
    });
    if (ok) {
      discardMutation.mutate(batch.id);
    }
  };

  const columns: Column<OpeningBalanceBatch>[] = [
    {
      key: 'period',
      header: t('payroll.openingBalances.cols.period'),
      primary: true,
      sortValue: (b) => b.tax_year * 100 + b.as_of_month,
      render: (b) => (
        <div>
          <div className="font-semibold text-gray-900 dark:text-slate-100 tabular-nums">
            {b.tax_year} · {t('payroll.openingBalances.asOfMonthShort', { month: monthName(b.as_of_month) })}
          </div>
          <div className="text-xs text-gray-500 dark:text-slate-400">{b.source_system}</div>
        </div>
      ),
    },
    {
      key: 'employees',
      header: t('payroll.columns.employees'),
      align: 'center',
      sortValue: (b) => b.employee_count,
      render: (b) => <span className="tabular-nums">{formatNumber(b.employee_count)}</span>,
    },
    {
      key: 'gross',
      header: t('payroll.openingBalances.controls.gross'),
      align: 'right',
      sortValue: (b) => b.control_total_gross,
      render: (b) => <span className="tabular-nums whitespace-nowrap">{formatMYR(b.control_total_gross)}</span>,
    },
    {
      key: 'pcb',
      hideOnMobile: true,
      header: t('payroll.openingBalances.controls.pcb'),
      align: 'right',
      sortValue: (b) => b.control_total_pcb,
      render: (b) => <span className="tabular-nums whitespace-nowrap">{formatMYR(b.control_total_pcb)}</span>,
    },
    {
      key: 'sha',
      hideOnMobile: true,
      header: t('payroll.openingBalances.sourceSha'),
      render: (b) => (
        <div className="inline-flex items-center gap-1">
          <code className="text-xs font-mono text-gray-600 dark:text-slate-300">
            {b.source_sha256.slice(0, 12)}…
          </code>
          <CopyButton value={b.source_sha256} label={t('payroll.openingBalances.sourceSha')} />
        </div>
      ),
    },
    {
      key: 'imported',
      hideOnMobile: true,
      header: t('payroll.openingBalances.importedAt'),
      sortValue: (b) => b.imported_at,
      render: (b) => <span className="text-xs tabular-nums">{formatDate(b.imported_at)}</span>,
    },
    {
      key: 'status',
      header: t('common.status'),
      align: 'center',
      render: (b) => (
        <span className={STATUS_BADGE[b.status] ?? 'badge badge-neutral'}>
          {t(`payroll.openingBalances.statuses.${b.status}`, { defaultValue: b.status })}
        </span>
      ),
    },
  ];

  const yearChoices = [taxYear - 1, taxYear, taxYear + 1].filter(
    (y, idx, arr) => y >= 2024 && arr.indexOf(y) === idx,
  );

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('payroll.openingBalances.title')}
        subtitle={t('payroll.openingBalances.subtitle')}
        breadcrumbs={[
          { label: t('nav.payroll'), href: '/payroll' },
          { label: t('payroll.openingBalances.title') },
        ]}
        actions={
          <>
            {canImport && (
              <button
                type="button"
                onClick={() => setShowImport(true)}
                className="btn-primary w-full sm:w-auto"
              >
                <Upload className="w-4 h-4" aria-hidden="true" />
                {t('payroll.openingBalances.importButton')}
              </button>
            )}
            <HelpArticleLink slug="opening-balances" compact />
          </>
        }
      />

      <div className="filter-bar flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-2 text-sm text-[var(--muted-foreground)]">
          <span className="font-medium text-[var(--foreground)]">{t('payroll.openingBalances.taxYear')}</span>
          <select
            value={taxYear}
            onChange={(e) => setTaxYear(Number(e.target.value))}
            className="form-input !w-auto"
            aria-label={t('payroll.openingBalances.taxYear')}
          >
            {yearChoices.map((y) => (
              <option key={y} value={y}>
                {y}
              </option>
            ))}
          </select>
        </label>
      </div>

      {isError ? (
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('payroll.openingBalances.loadFailed')}
            description={getErrorMessage(error, t('payroll.openingBalances.loadFailed'))}
            action={
              <button type="button" onClick={() => void refetch()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : (
        <DataTable
          columns={columns}
          data={batches}
          perPage={15}
          isLoading={isLoading}
          mobileActionsLayout="footer"
          emptyMessage={t('payroll.openingBalances.empty', { year: taxYear })}
          emptyIcon={<FileSpreadsheet className="w-8 h-8 text-[var(--subtle-foreground)]" aria-hidden="true" />}
          rowKey={(b) => b.id}
          renderActions={(b) => {
            const isOwnDraft = Boolean(user?.id) && b.imported_by === user?.id;
            const selfBlocked = isOwnDraft;
            return (
              <div className="flex flex-wrap items-center justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setSelectedBatchId(b.id)}
                  className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                >
                  <Eye className="w-3.5 h-3.5" aria-hidden="true" />
                  {t('common.view')}
                </button>
                {canImport && b.status === 'draft' && (
                  <button
                    type="button"
                    disabled={discardMutation.isPending}
                    onClick={() => void handleDiscard(b)}
                    className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 disabled:opacity-50"
                  >
                    <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                    {t('payroll.openingBalances.discardAction')}
                  </button>
                )}
                {canReconcile && b.status === 'draft' && (
                  <button
                    type="button"
                    disabled={selfBlocked || reconcileMutation.isPending}
                    title={selfBlocked ? t('payroll.openingBalances.selfReconcileBlocked') : undefined}
                    onClick={() => void handleReconcile(b)}
                    className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs border-emerald-300 dark:border-emerald-700 text-emerald-700 dark:text-emerald-300 hover:bg-emerald-50 dark:hover:bg-emerald-500/10 disabled:opacity-50"
                  >
                    {reconcileMutation.isPending ? (
                      <CheckCircle2 className="w-3.5 h-3.5 animate-pulse" aria-hidden="true" />
                    ) : (
                      <ShieldCheck className="w-3.5 h-3.5" aria-hidden="true" />
                    )}
                    {t('payroll.openingBalances.reconcileAction')}
                  </button>
                )}
              </div>
            );
          }}
        />
      )}

      <OpeningBalanceDetailModal
        batchId={selectedBatchId}
        onClose={() => setSelectedBatchId(null)}
      />

      <OpeningBalanceImportModal
        open={showImport}
        defaultTaxYear={taxYear}
        onClose={() => setShowImport(false)}
        onImported={() => {
          void queryClient.invalidateQueries({ queryKey: ['openingBalances'] });
          void queryClient.invalidateQueries({ queryKey: ['payrollOverview'] });
        }}
      />
    </div>
  );
}
