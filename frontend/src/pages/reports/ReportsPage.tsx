import { type KeyboardEvent, lazy, Suspense, useEffect, useId, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQuery } from '@tanstack/react-query';
import { AlertTriangle, CheckCircle2, Download, FileText, Loader2 } from 'lucide-react';
import { usePermissions } from '@/hooks/usePermissions';
import { getReportPeriods, getPayrollSummary, getPayrollByDepartment, getLeaveReport, getClaimsReport, getStatutoryReport, getStatutoryPreflight, getHrdfSummary, downloadStatutoryExport, getEaEmployees, getFormESummary, listCp22Queue } from '@/api/reports';
import { DataTable } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { downloadCsv, senToPlainRm } from '@/lib/csv';
import { formatNumber } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import { getLeaveEligibility } from './leaveReportHelpers';
import { SummaryField } from './ReportShared';
import { fmt, monthShort, type ReportTab, type StatutoryFileType } from './reportConfig';
import { deptColumns, payrollColumns, statutoryColumns } from './reportColumns';

const LeaveEntitlementReport = lazy(() =>
  import('./LeaveEntitlementReport').then((m) => ({ default: m.LeaveEntitlementReport }))
);
const ClaimsSummaryReport = lazy(() =>
  import('./ClaimsSummaryReport').then((m) => ({ default: m.ClaimsSummaryReport }))
);
const EaFormTab = lazy(() =>
  import('./EaFormTab').then((m) => ({ default: m.EaFormTab }))
);
const FormETab = lazy(() =>
  import('./FormETab').then((m) => ({ default: m.FormETab }))
);
const Cp22QueueTab = lazy(() =>
  import('./Cp22QueueTab').then((m) => ({ default: m.Cp22QueueTab }))
);

const STATUTORY_FORMAT_OPTIONS: Partial<Record<StatutoryFileType, readonly string[]>> = {
  epf: ['iakaun', 'csv'],
  socso: ['assist', 'csv'],
  eis: ['assist', 'csv'],
  pcb: ['ecp39', 'cp39', 'csv'],
  hrdf: ['etris', 'csv'],
};

export function ReportsPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const tabsIdPrefix = useId();
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const { can } = usePermissions();
  const canViewPayroll = can('view_payroll');
  const canViewStatutory = can('view_statutory_exports');
  const [searchParams, setSearchParams] = useSearchParams();
  const [downloadingExport, setDownloadingExport] = useState<StatutoryFileType | null>(null);
  const [statutoryFormats, setStatutoryFormats] = useState<Partial<Record<StatutoryFileType, string>>>({
    epf: 'iakaun',
    socso: 'assist',
    eis: 'assist',
    pcb: 'ecp39',
    hrdf: 'etris',
  });
  const [showPreflightIssues, setShowPreflightIssues] = useState(false);

  const tabs = useMemo(() => {
    const list: { key: ReportTab; label: string }[] = [];
    if (canViewPayroll) {
      list.push({ key: 'payroll', label: t('reports.tabs.payroll') });
      list.push({ key: 'department', label: t('reports.tabs.department') });
    }
    if (canViewStatutory) {
      list.push({ key: 'statutory', label: t('reports.tabs.statutory') });
      list.push({ key: 'ea_form', label: t('reports.tabs.eaForm') });
      list.push({ key: 'form_e', label: t('reports.tabs.formE') });
      list.push({ key: 'cp22', label: t('reports.tabs.cp22Queue') });
    }
    list.push({ key: 'leave', label: t('reports.tabs.leave') });
    list.push({ key: 'claims', label: t('reports.tabs.claims') });
    return list;
  }, [canViewPayroll, canViewStatutory, t]);

  const defaultTab = tabs[0]?.key ?? 'leave';
  const rawTab = searchParams.get('tab') as ReportTab | null;
  const tab: ReportTab = rawTab && tabs.some((item) => item.key === rawTab) ? rawTab : defaultTab;

  const today = new Date();
  const fallbackYear = today.getFullYear();
  const fallbackMonth = today.getMonth() + 1;

  const parsedUrlYear = Number(searchParams.get('year'));
  const hasValidUrlYear = Number.isInteger(parsedUrlYear) && parsedUrlYear >= 2000 && parsedUrlYear <= 2100;
  const parsedUrlMonth = Number(searchParams.get('month'));
  const hasValidUrlMonth = Number.isInteger(parsedUrlMonth) && parsedUrlMonth >= 1 && parsedUrlMonth <= 12;

  const [year, setYearState] = useState(() => (hasValidUrlYear ? parsedUrlYear : fallbackYear));
  const [month, setMonthState] = useState(() => (hasValidUrlMonth ? parsedUrlMonth : fallbackMonth));
  const [hasInitializedPeriods, setHasInitializedPeriods] = useState(hasValidUrlYear || hasValidUrlMonth);

  const updateParams = (patch: { tab?: ReportTab; year?: number; month?: number }) => {
    const next = new URLSearchParams(searchParams);
    if (patch.tab !== undefined) next.set('tab', patch.tab);
    if (patch.year !== undefined) next.set('year', String(patch.year));
    if (patch.month !== undefined) next.set('month', String(patch.month));
    setSearchParams(next, { replace: true });
  };

  const handleTabChange = (nextTab: ReportTab) => {
    updateParams({ tab: nextTab });
  };

  useEffect(() => {
    const idx = tabs.findIndex((item) => item.key === tab);
    if (idx >= 0) {
      tabRefs.current[idx]?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
    }
  }, [tab, tabs]);

  const handleTabKeyDown = (event: KeyboardEvent<HTMLButtonElement>, currentIndex: number) => {
    let targetIndex: number | null = null;
    if (event.key === 'ArrowRight') {
      targetIndex = (currentIndex + 1) % tabs.length;
    } else if (event.key === 'ArrowLeft') {
      targetIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    } else if (event.key === 'Home') {
      targetIndex = 0;
    } else if (event.key === 'End') {
      targetIndex = tabs.length - 1;
    }
    if (targetIndex === null) return;
    event.preventDefault();
    const targetTab = tabs[targetIndex];
    if (!targetTab) return;
    handleTabChange(targetTab.key);
    tabRefs.current[targetIndex]?.focus();
  };

  const handleYearChange = (nextYear: number) => {
    setYearState(nextYear);
    updateParams({ year: nextYear });
  };

  const handleMonthChange = (nextMonth: number) => {
    setMonthState(nextMonth);
    updateParams({ month: nextMonth });
  };

  const periodsQuery = useQuery({
    queryKey: ['report-periods'],
    queryFn: getReportPeriods,
  });

  const payrollMonthsByYear = useMemo(
    () => new Map((periodsQuery.data?.payroll_months ?? []).map((period) => [period.year, period.months])),
    [periodsQuery.data?.payroll_months]
  );

  const yearOptions = useMemo(() => {
    const source = (() => {
      switch (tab) {
        case 'payroll':
        case 'department':
        case 'statutory':
          return periodsQuery.data?.payroll_years;
        case 'leave':
          return periodsQuery.data?.leave_years;
        case 'claims':
          return periodsQuery.data?.claims_years;
        case 'ea_form':
        case 'form_e':
          return periodsQuery.data?.ea_form_years;
      }
    })();

    return source && source.length > 0 ? source : [periodsQuery.data?.default_year ?? fallbackYear];
  }, [fallbackYear, periodsQuery.data, tab]);

  const monthOptions = useMemo(() => {
    const availableMonths = payrollMonthsByYear.get(year);
    if (availableMonths && availableMonths.length > 0) {
      return availableMonths;
    }
    return [periodsQuery.data?.default_month ?? fallbackMonth];
  }, [fallbackMonth, payrollMonthsByYear, periodsQuery.data?.default_month, year]);

  useEffect(() => {
    if (!periodsQuery.data || hasInitializedPeriods) {
      return;
    }

    setYearState(periodsQuery.data.default_year);
    setMonthState(periodsQuery.data.default_month);
    setHasInitializedPeriods(true);
  }, [hasInitializedPeriods, periodsQuery.data]);

  useEffect(() => {
    if (!periodsQuery.data || yearOptions.length === 0 || yearOptions.includes(year)) {
      return;
    }

    const clampedYear = yearOptions[yearOptions.length - 1];
    setYearState(clampedYear);
    setSearchParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        next.set('year', String(clampedYear));
        return next;
      },
      { replace: true },
    );
  }, [periodsQuery.data, setSearchParams, year, yearOptions]);

  useEffect(() => {
    if (
      !periodsQuery.data ||
      !['department', 'statutory'].includes(tab) ||
      monthOptions.length === 0 ||
      monthOptions.includes(month)
    ) {
      return;
    }

    const clampedMonth = monthOptions[monthOptions.length - 1];
    setMonthState(clampedMonth);
    setSearchParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        next.set('month', String(clampedMonth));
        return next;
      },
      { replace: true },
    );
  }, [month, monthOptions, periodsQuery.data, setSearchParams, tab]);

  const payrollQuery = useQuery({
    queryKey: ['report-payroll', year],
    queryFn: () => getPayrollSummary(year),
    enabled: tab === 'payroll' && canViewPayroll,
  });

  const deptQuery = useQuery({
    queryKey: ['report-dept', year, month],
    queryFn: () => getPayrollByDepartment(year, month),
    enabled: tab === 'department' && canViewPayroll,
  });

  const statutoryQuery = useQuery({
    queryKey: ['report-statutory', year, month],
    queryFn: () => getStatutoryReport(year, month),
    enabled: tab === 'statutory' && canViewStatutory,
  });

  const hrdfQuery = useQuery({
    queryKey: ['report-hrdf', year, month],
    queryFn: () => getHrdfSummary(year, month),
    enabled: tab === 'statutory' && canViewStatutory,
  });

  const preflightQuery = useQuery({
    queryKey: ['report-statutory-preflight', year, month],
    queryFn: () => getStatutoryPreflight(year, month),
    enabled: tab === 'statutory' && canViewStatutory,
  });

  const leaveQuery = useQuery({
    queryKey: ['report-leave', year],
    queryFn: () => getLeaveReport(year),
    enabled: tab === 'leave',
  });

  const claimsQuery = useQuery({
    queryKey: ['report-claims', year],
    queryFn: () => getClaimsReport(`${year}-01-01`, `${year}-12-31`),
    enabled: tab === 'claims',
  });

  const eaQuery = useQuery({
    queryKey: ['report-ea', year],
    queryFn: () => getEaEmployees(year),
    enabled: tab === 'ea_form' && canViewStatutory,
  });

  const formEQuery = useQuery({
    queryKey: ['report-form-e', year],
    queryFn: () => getFormESummary(year),
    enabled: tab === 'form_e' && canViewStatutory,
  });

  const cp22QueueQuery = useQuery({
    queryKey: ['report-cp22-queue', year],
    queryFn: () => listCp22Queue(year),
    enabled: tab === 'cp22' && canViewStatutory,
  });

  // `@/lib/csv` is the single escaping authority — do not pre-quote a value on
  // the way in, or the helper doubles it. It mirrors the backend's
  // `csv_helpers`, so a report downloaded here and the same data pulled from the
  // API escape identically.
  const exportCSV = (headers: string[], rows: unknown[][], filename: string) =>
    downloadCsv(filename, headers, rows);

  const handleStatutoryExport = async (type: StatutoryFileType) => {
    setDownloadingExport(type);
    try {
      const fmt = statutoryFormats[type];
      if (fmt) {
        await downloadStatutoryExport(type, year, month, fmt);
      } else {
        await downloadStatutoryExport(type, year, month);
      }
    } catch (err) {
      toast.error(getErrorMessage(err, t('reports.downloadFailed')));
    } finally {
      setDownloadingExport(null);
    }
  };

  const subtitle = canViewPayroll || canViewStatutory ? t('reports.subtitlePayroll') : t('reports.subtitleHr');
  const activeTabId = `${tabsIdPrefix}-tab-${tab}`;
  const activePanelId = `${tabsIdPrefix}-panel-${tab}`;

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('reports.title')}
        subtitle={subtitle}
        actions={
          <div className={`no-print ${tab === 'department' || tab === 'statutory' ? 'grid grid-cols-2' : 'flex'} sm:flex sm:items-center gap-2 w-full sm:w-auto`}>
            <select
              value={year}
              onChange={(e) => handleYearChange(Number(e.target.value))}
              className="form-input w-full sm:!w-auto min-h-11 sm:min-h-10"
              aria-label={t('reports.filterYear')}
            >
              {yearOptions.map((optionYear) => (
                <option key={optionYear} value={optionYear}>{optionYear}</option>
              ))}
            </select>
            {(tab === 'department' || tab === 'statutory') && (
              <select
                value={month}
                onChange={(e) => handleMonthChange(Number(e.target.value))}
                className="form-input w-full sm:!w-auto min-h-11 sm:min-h-10"
                aria-label={t('reports.filterMonth')}
              >
                {monthOptions.map((optionMonth) => (
                  <option key={optionMonth} value={optionMonth}>{monthShort(optionMonth)}</option>
                ))}
              </select>
            )}
          </div>
        }
      />

      {periodsQuery.isError && (
        <div
          className="no-print rounded-xl border border-amber-200 dark:border-amber-900/50 bg-amber-50 dark:bg-amber-950/30 px-4 py-3 text-sm text-amber-800 dark:text-amber-200 flex flex-wrap items-center justify-between gap-2"
          role="alert"
        >
          <span>{getErrorMessage(periodsQuery.error, t('reports.periodsLoadFailed'))}</span>
          <button type="button" onClick={() => void periodsQuery.refetch()} className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 text-xs">
            {t('common.retry')}
          </button>
        </div>
      )}

      {/* Tabs */}
      <div
        role="tablist"
        aria-label={t('reports.tabsLabel')}
        className="no-print flex gap-1 border-b border-gray-200 dark:border-slate-800 overflow-x-auto"
      >
        {tabs.map((tabDef, idx) => {
          const isSelected = tab === tabDef.key;
          return (
            <button
              key={tabDef.key}
              ref={(el) => {
                tabRefs.current[idx] = el;
              }}
              id={`${tabsIdPrefix}-tab-${tabDef.key}`}
              type="button"
              role="tab"
              aria-selected={isSelected}
              tabIndex={isSelected ? 0 : -1}
              aria-controls={isSelected ? activePanelId : undefined}
              onClick={() => handleTabChange(tabDef.key)}
              onKeyDown={(e) => handleTabKeyDown(e, idx)}
              className={`min-h-11 px-4 py-2.5 text-sm font-medium border-b-2 whitespace-nowrap shrink-0 transition-all-fast focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                isSelected
                  ? 'border-[var(--accent-1)] text-gray-900 dark:text-slate-100'
                  : 'border-transparent text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200'
              }`}
            >
              {tabDef.label}
            </button>
          );
        })}
      </div>

      <div id={activePanelId} role="tabpanel" aria-labelledby={activeTabId}>
        {/* Payroll Summary */}
        {tab === 'payroll' && canViewPayroll && (
          <div className="space-y-3">
            {payrollQuery.isError ? (
              <div className="card">
                <EmptyState
                  icon={AlertTriangle}
                  title={t('reports.loadFailed')}
                  description={getErrorMessage(payrollQuery.error, t('reports.loadFailed'))}
                  action={
                    <button type="button" onClick={() => void payrollQuery.refetch()} className="btn-primary">
                      {t('common.retry')}
                    </button>
                  }
                />
              </div>
            ) : (
              <>
                {payrollQuery.data && payrollQuery.data.length > 0 && (
                  <div className="flex flex-wrap justify-between items-center gap-2">
                    <h2 className="font-semibold text-gray-900 dark:text-slate-100">{t('reports.payrollSummaryTitle', { year })}</h2>
                    <button
                      type="button"
                      onClick={() =>
                        exportCSV(
                          // i18n-ok: CSV file content for downstream tooling, not UI copy.
                          ['Period', 'Employees', 'Gross', 'Net', 'EPF(EE)', 'EPF(ER)', 'SOCSO(EE)', 'SOCSO(ER)', 'EIS(EE)', 'EIS(ER)', 'PCB', 'Zakat', 'Employer Cost'],
                          payrollQuery.data!.map((r) => [
                            r.period, r.employee_count, senToPlainRm(r.total_gross), senToPlainRm(r.total_net),
                            senToPlainRm(r.total_epf_employee), senToPlainRm(r.total_epf_employer),
                            senToPlainRm(r.total_socso_employee), senToPlainRm(r.total_socso_employer),
                            senToPlainRm(r.total_eis_employee), senToPlainRm(r.total_eis_employer),
                            senToPlainRm(r.total_pcb), senToPlainRm(r.total_zakat), senToPlainRm(r.total_employer_cost),
                          ]),
                          `payroll-summary-${year}.csv`
                        )
                      }
                      className="no-print btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 !text-xs"
                    >
                      <Download className="w-3.5 h-3.5" aria-hidden="true" /> {t('reports.exportCsv')}
                    </button>
                  </div>
                )}
                <DataTable
                  columns={payrollColumns(t)}
                  data={payrollQuery.data ?? []}
                  perPage={12}
                  isLoading={payrollQuery.isLoading}
                  emptyMessage={t('reports.noPayrollData', { year })}
                  emptyIcon={<FileText className="w-8 h-8 text-gray-300 dark:text-slate-600" aria-hidden="true" />}
                  rowKey={(r, i) => `${r.period}-${i}`}
                  summaryTitle={(r) => t('reports.payrollForPeriod', { period: r.period })}
                  renderSummary={(r) => (
                    <div className="grid grid-cols-2 gap-4">
                      <SummaryField label={t('reports.cols.period')} value={r.period} />
                      <SummaryField label={t('reports.cols.employees')} value={formatNumber(r.employee_count)} />
                      <SummaryField label={t('reports.cols.totalGross')} value={fmt(r.total_gross)} />
                      <SummaryField label={t('reports.cols.totalNet')} value={fmt(r.total_net)} />
                      <SummaryField label={t('reports.cols.epfEmployee')} value={fmt(r.total_epf_employee)} />
                      <SummaryField label={t('reports.cols.epfEmployer')} value={fmt(r.total_epf_employer)} />
                      <SummaryField label={t('reports.cols.socsoEmployee')} value={fmt(r.total_socso_employee)} />
                      <SummaryField label={t('reports.cols.socsoEmployer')} value={fmt(r.total_socso_employer)} />
                      <SummaryField label={t('reports.cols.eisEmployee')} value={fmt(r.total_eis_employee)} />
                      <SummaryField label={t('reports.cols.eisEmployer')} value={fmt(r.total_eis_employer)} />
                      <SummaryField label={t('payroll.fields.lindung24hShort')} value={fmt(r.total_lindung_24h_employee ?? 0)} />
                      <SummaryField label={t('reports.cols.pcb')} value={fmt(r.total_pcb)} />
                      {/* i18n-ok: Malaysian statutory deduction code */}
                      <SummaryField label="CP38" value={fmt(r.total_cp38 ?? 0)} />
                      <SummaryField label={t('reports.cols.zakat')} value={fmt(r.total_zakat)} />
                      <div className="col-span-2 pt-2 border-t border-gray-100 dark:border-slate-800">
                        <SummaryField label={t('reports.cols.totalEmployerCost')} value={fmt(r.total_employer_cost)} />
                      </div>
                    </div>
                  )}
                />
              </>
            )}
          </div>
        )}

        {/* Department Breakdown */}
        {tab === 'department' && canViewPayroll && (
          <div className="space-y-3">
            {deptQuery.isError ? (
              <div className="card">
                <EmptyState
                  icon={AlertTriangle}
                  title={t('reports.loadFailed')}
                  description={getErrorMessage(deptQuery.error, t('reports.loadFailed'))}
                  action={
                    <button type="button" onClick={() => void deptQuery.refetch()} className="btn-primary">
                      {t('common.retry')}
                    </button>
                  }
                />
              </div>
            ) : (
              <>
                <div className="flex flex-wrap justify-between items-center gap-2">
                  <h2 className="font-semibold text-gray-900 dark:text-slate-100">
                    {t('reports.deptTitle', { month: monthShort(month), year })}
                  </h2>
                  {deptQuery.data && deptQuery.data.length > 0 && (
                    <button
                      type="button"
                      onClick={() =>
                        exportCSV(
                          // i18n-ok: CSV file content for downstream tooling, not UI copy.
                          ['Department', 'Employees', 'Gross', 'Net', 'Employer Cost'],
                          deptQuery.data!.map((r) => [
                            r.department || 'Unassigned',
                            r.employee_count,
                            senToPlainRm(r.total_gross),
                            senToPlainRm(r.total_net),
                            senToPlainRm(r.total_employer_cost),
                          ]),
                          `department-payroll-${year}-${String(month).padStart(2, '0')}.csv`
                        )
                      }
                      className="no-print btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 !text-xs"
                    >
                      <Download className="w-3.5 h-3.5" aria-hidden="true" /> {t('reports.exportCsv')}
                    </button>
                  )}
                </div>
                <DataTable
                  columns={deptColumns(t)}
                  data={deptQuery.data ?? []}
                  perPage={10}
                  isLoading={deptQuery.isLoading}
                  emptyMessage={t('common.noData')}
                  rowKey={(r) => r.department || 'unassigned'} // i18n-ok: key, not display
                  summaryTitle={(r) => t('reports.deptSummaryTitle', { department: r.department || t('common.unassigned') })}
                  renderSummary={(r) => (
                    <div className="grid grid-cols-2 gap-4">
                      <SummaryField label={t('common.department')} value={r.department || t('common.unassigned')} />
                      <SummaryField label={t('reports.cols.employees')} value={formatNumber(r.employee_count)} />
                      <SummaryField label={t('reports.cols.totalGross')} value={fmt(r.total_gross)} />
                      <SummaryField label={t('reports.cols.totalNet')} value={fmt(r.total_net)} />
                      <div className="col-span-2 pt-2 border-t border-gray-100 dark:border-slate-800">
                        <SummaryField label={t('reports.cols.employerCost')} value={fmt(r.total_employer_cost)} />
                      </div>
                    </div>
                  )}
                />
              </>
            )}
          </div>
        )}

        {/* Statutory Report */}
        {tab === 'statutory' && canViewStatutory && (
          <div className="space-y-3">
            {preflightQuery.data && (
              <div
                className={`no-print rounded-xl border p-4 space-y-2 ${
                  preflightQuery.data.ready
                    ? 'border-emerald-200 bg-emerald-50/70 dark:border-emerald-500/30 dark:bg-emerald-950/20'
                    : 'border-amber-200 bg-amber-50/70 dark:border-amber-500/30 dark:bg-amber-950/20'
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-sm font-medium text-gray-900 dark:text-slate-100">
                    {preflightQuery.data.ready ? (
                      <CheckCircle2 className="w-4 h-4 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                    ) : (
                      <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                    )}
                    <span>
                      {preflightQuery.data.ready
                        ? t('reports.preflight.ready', { count: preflightQuery.data.employee_count })
                        : t('reports.preflight.issuesSummary', {
                            errors: preflightQuery.data.error_count,
                            warnings: preflightQuery.data.warning_count,
                          })}
                    </span>
                  </div>
                  {preflightQuery.data.issues.length > 0 && (
                    <button
                      type="button"
                      onClick={() => setShowPreflightIssues((prev) => !prev)}
                      className="btn-secondary min-h-8 !py-1 !px-2.5 !text-xs"
                    >
                      {showPreflightIssues
                        ? t('reports.preflight.hideDetails')
                        : t('reports.preflight.viewDetails', { count: preflightQuery.data.issues.length })}
                    </button>
                  )}
                </div>
                {showPreflightIssues && preflightQuery.data.issues.length > 0 && (
                  <ul className="divide-y divide-amber-200/60 dark:divide-slate-700/60 text-xs max-h-56 overflow-y-auto">
                    {preflightQuery.data.issues.map((issue, idx) => (
                      <li key={idx} className="py-1.5 flex flex-wrap items-center gap-2">
                        <span
                          className={`px-1.5 py-0.5 rounded font-semibold uppercase text-[10px] ${
                            issue.severity === 'error'
                              ? 'bg-red-100 text-red-700 dark:bg-red-500/20 dark:text-red-300'
                              : 'bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300'
                          }`}
                        >
                          {issue.agency}
                        </span>
                        {issue.employee_name && (
                          <span className="font-medium text-gray-800 dark:text-slate-200">
                            {issue.employee_name}
                            {issue.employee_number ? ` (${issue.employee_number})` : ''}
                          </span>
                        )}
                        <span className="text-gray-600 dark:text-slate-300">{issue.message}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
            {/* Statutory Export Buttons */}
            <div className="no-print bg-white dark:bg-slate-900 rounded-xl border border-gray-200 dark:border-slate-800 p-4">
              <h3 className="text-sm font-medium text-gray-700 dark:text-slate-200 mb-3">
                {t('reports.downloadSubmission', { month: monthShort(month), year })}
              </h3>
              <div className="grid grid-cols-1 sm:flex sm:flex-wrap gap-2">
                {(['epf', 'socso', 'eis', 'lindung-24h', 'pcb', 'hrdf'] as const).map((exportType) => {
                  const hrdfBlocked =
                    exportType === 'hrdf' && hrdfQuery.data?.hrdf_enabled === false;
                  const formatOpts = STATUTORY_FORMAT_OPTIONS[exportType];
                  return (
                    <div key={exportType} className="inline-flex items-center gap-1">
                      {formatOpts && (
                        <select
                          value={statutoryFormats[exportType] ?? formatOpts[0]}
                          onChange={(e) =>
                            setStatutoryFormats((prev) => ({
                              ...prev,
                              [exportType]: e.target.value,
                            }))
                          }
                          aria-label={t('reports.formatFor', {
                            file: t(`reports.statutoryFiles.${exportType}`),
                          })}
                          className="form-input !w-auto min-h-11 sm:min-h-9 !py-1 text-xs"
                        >
                          {formatOpts.map((fmtOpt) => (
                            <option key={fmtOpt} value={fmtOpt}>
                              {t(`reports.exportFormats.${fmtOpt}`)}
                            </option>
                          ))}
                        </select>
                      )}
                      <button
                        type="button"
                        onClick={() => handleStatutoryExport(exportType)}
                        disabled={downloadingExport !== null || hrdfBlocked}
                        title={hrdfBlocked ? t('reports.hrdfDisabled') : undefined}
                        className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 !text-xs w-full sm:w-auto disabled:opacity-50"
                      >
                        {downloadingExport === exportType ? (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                        ) : (
                          <Download className="w-3.5 h-3.5" aria-hidden="true" />
                        )}
                        {downloadingExport === exportType
                          ? t('common.downloading')
                          : t(`reports.statutoryFiles.${exportType}`)}
                      </button>
                    </div>
                  );
                })}
              </div>
            </div>

            {hrdfQuery.data && (
              <div className="bg-white dark:bg-slate-900 rounded-xl border border-gray-200 dark:border-slate-800 p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                <div className="space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="text-sm font-medium text-gray-900 dark:text-slate-100">
                      {t('reports.hrdfBannerTitle', { month: monthShort(month), year })}
                    </h3>
                    <span className={`inline-flex rounded-full px-2 py-0.5 text-xs font-medium ${hrdfQuery.data.hrdf_enabled ? 'bg-green-50 text-green-700 dark:bg-emerald-500/15 dark:text-emerald-300' : 'bg-gray-100 text-gray-600 dark:bg-slate-800 dark:text-slate-300'}`}>
                      {hrdfQuery.data.hrdf_enabled ? t('reports.hrdfEnabled') : t('reports.hrdfDisabled')}
                    </span>
                  </div>
                  <p className="text-xs text-gray-500 dark:text-slate-400 tabular-nums">
                    {[
                      hrdfQuery.data.hrdf_number
                        ? t('reports.hrdfNumber', { number: hrdfQuery.data.hrdf_number })
                        : null,
                      t('reports.hrdfRate', { rate: hrdfQuery.data.rate_percent }),
                      t('reports.hrdfEligibleCount', { count: hrdfQuery.data.eligible_employee_count }),
                    ]
                      .filter(Boolean)
                      .join(' · ')}
                  </p>
                </div>
                <div className="flex items-center gap-6 text-sm tabular-nums shrink-0">
                  <div>
                    <p className="text-xs text-gray-500 dark:text-slate-400">{t('reports.hrdfLiableWages')}</p>
                    <p className="font-semibold text-gray-900 dark:text-slate-100">{fmt(hrdfQuery.data.total_liable_wages)}</p>
                  </div>
                  <div>
                    <p className="text-xs text-gray-500 dark:text-slate-400">{t('reports.hrdfTotalLevy')}</p>
                    <p className="font-semibold text-gray-900 dark:text-slate-100">{fmt(hrdfQuery.data.total_levy)}</p>
                  </div>
                </div>
              </div>
            )}

            {statutoryQuery.isError ? (
              <div className="card">
                <EmptyState
                  icon={AlertTriangle}
                  title={t('reports.loadFailed')}
                  description={getErrorMessage(statutoryQuery.error, t('reports.loadFailed'))}
                  action={
                    <button type="button" onClick={() => void statutoryQuery.refetch()} className="btn-primary">
                      {t('common.retry')}
                    </button>
                  }
                />
              </div>
            ) : (
              <>
                <div className="flex flex-wrap justify-between items-center gap-2">
                  <h2 className="font-semibold text-gray-900 dark:text-slate-100">
                    {t('reports.statutoryTitle', { month: monthShort(month), year })}
                  </h2>
                  {statutoryQuery.data && statutoryQuery.data.length > 0 && (
                    <button
                      type="button"
                      onClick={() =>
                        exportCSV(
                          // i18n-ok: CSV file content for downstream tooling, not UI copy.
                          ['Employee', 'ID', 'IC', 'EPF No', 'Gross', 'EPF(EE)', 'EPF(ER)', 'SOCSO(EE)', 'SOCSO(ER)', 'EIS(EE)', 'EIS(ER)', 'LINDUNG 24h', 'PCB', 'CP38', 'Zakat'],
                          statutoryQuery.data!.map((r) => [
                            r.employee_name, r.employee_number, r.ic_number, r.epf_number,
                            senToPlainRm(r.gross_salary), senToPlainRm(r.epf_employee), senToPlainRm(r.epf_employer),
                            senToPlainRm(r.socso_employee), senToPlainRm(r.socso_employer),
                            senToPlainRm(r.eis_employee), senToPlainRm(r.eis_employer),
                            senToPlainRm(r.lindung_24h_employee), senToPlainRm(r.pcb_amount), senToPlainRm(r.cp38_amount), senToPlainRm(r.zakat_amount),
                          ]),
                          `statutory-${year}-${String(month).padStart(2, '0')}.csv`
                        )
                      }
                      className="no-print btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 !text-xs"
                    >
                      <Download className="w-3.5 h-3.5" aria-hidden="true" /> {t('reports.exportCsv')}
                    </button>
                  )}
                </div>
                <DataTable
                  columns={statutoryColumns(t)}
                  data={statutoryQuery.data ?? []}
                  perPage={10}
                  isLoading={statutoryQuery.isLoading}
                  emptyMessage={t('common.noData')}
                  rowKey={(r) => r.employee_number}
                  summaryTitle={(r) => t('reports.statutorySummaryTitle', { name: r.employee_name })}
                  renderSummary={(r) => (
                    <div className="grid grid-cols-2 gap-4">
                      <SummaryField label={t('common.employee')} value={r.employee_name} />
                      <SummaryField label={t('common.id')} value={r.employee_number} />
                      <SummaryField label={t('reports.cols.icNumber')} value={r.ic_number || '\u2014'} />
                      <SummaryField label={t('reports.cols.epfNumber')} value={r.epf_number || '\u2014'} />
                      <SummaryField label={t('reports.cols.grossSalary')} value={fmt(r.gross_salary)} />
                      <SummaryField label={t('reports.cols.basicSalary')} value={fmt(r.basic_salary)} />
                      <SummaryField label={t('reports.cols.epfEmployee')} value={fmt(r.epf_employee)} />
                      <SummaryField label={t('reports.cols.epfEmployer')} value={fmt(r.epf_employer)} />
                      <SummaryField label={t('reports.cols.socsoEmployee')} value={fmt(r.socso_employee)} />
                      <SummaryField label={t('reports.cols.socsoEmployer')} value={fmt(r.socso_employer)} />
                      <SummaryField label={t('reports.cols.eisEmployee')} value={fmt(r.eis_employee)} />
                      <SummaryField label={t('reports.cols.eisEmployer')} value={fmt(r.eis_employer)} />
                      <SummaryField label={t('reports.cols.lindung24h')} value={fmt(r.lindung_24h_employee)} />
                      <SummaryField label={t('reports.cols.pcb')} value={fmt(r.pcb_amount)} />
                      <SummaryField label={t('reports.cols.cp38')} value={fmt(r.cp38_amount)} />
                      <SummaryField label={t('reports.cols.zakat')} value={fmt(r.zakat_amount)} />
                    </div>
                  )}
                />
              </>
            )}
          </div>
        )}

        {/* Leave Entitlement Report */}
        {tab === 'leave' && (
          <Suspense fallback={null}>
            <LeaveEntitlementReport
              data={leaveQuery.data}
              isLoading={leaveQuery.isLoading}
              isError={leaveQuery.isError}
              error={leaveQuery.error}
              onRetry={() => void leaveQuery.refetch()}
              year={year}
              onExport={() => {
                if (!leaveQuery.data) return;
                exportCSV(
                  // i18n-ok: CSV file content for downstream tooling, not UI copy.
                  ['Employee', 'ID', 'Department', 'Leave Type', 'Status', 'Entitled', 'Taken', 'Pending', 'Balance'],
                  leaveQuery.data.map((r) => {
                    const elig = getLeaveEligibility(t, r.leave_type_name, r.gender, r.marital_status, r.num_children);
                    return [
                      r.employee_name, r.employee_number, r.department,
                      // i18n-ok: CSV cell values, not UI copy.
                      r.leave_type_name, elig.eligible ? 'Eligible' : elig.reason || 'Not eligible',
                      r.entitled_days, r.taken_days, r.pending_days, r.balance,
                    ];
                  }),
                  `leave-entitlement-${year}.csv`
                );
              }}
            />
          </Suspense>
        )}

        {/* EA Form */}
        {tab === 'ea_form' && canViewStatutory && (
          <Suspense fallback={null}>
            <EaFormTab
              data={eaQuery.data}
              isLoading={eaQuery.isLoading}
              isError={eaQuery.isError}
              error={eaQuery.error}
              onRetry={() => void eaQuery.refetch()}
              year={year}
            />
          </Suspense>
        )}

        {/* Form E / CP8D */}
        {tab === 'form_e' && canViewStatutory && (
          <Suspense fallback={null}>
            <FormETab
              data={formEQuery.data}
              isLoading={formEQuery.isLoading}
              isError={formEQuery.isError}
              error={formEQuery.error}
              onRetry={() => void formEQuery.refetch()}
              year={year}
            />
          </Suspense>
        )}

        {/* CP22 / CP22A Filing Queue */}
        {tab === 'cp22' && canViewStatutory && (
          <Suspense fallback={null}>
            <Cp22QueueTab
              data={cp22QueueQuery.data}
              isLoading={cp22QueueQuery.isLoading}
              isError={cp22QueueQuery.isError}
              error={cp22QueueQuery.error}
              onRetry={() => void cp22QueueQuery.refetch()}
              year={year}
            />
          </Suspense>
        )}

        {/* Claims Report */}
        {tab === 'claims' && (
          <Suspense fallback={null}>
            <ClaimsSummaryReport
              data={claimsQuery.data}
              isLoading={claimsQuery.isLoading}
              isError={claimsQuery.isError}
              error={claimsQuery.error}
              onRetry={() => void claimsQuery.refetch()}
              year={year}
              onExport={() => {
                if (!claimsQuery.data) return;
                exportCSV(
                  // i18n-ok: CSV file content for downstream tooling, not UI copy.
                  ['Employee', 'ID', 'Department', 'Total Claims', 'Total Amount', 'Approved', 'Approved Amount', 'Pending', 'Pending Amount', 'Rejected'],
                  claimsQuery.data.map((r) => [
                    r.employee_name, r.employee_number, r.department,
                    r.total_claims, senToPlainRm(r.total_amount),
                    r.approved_count, senToPlainRm(r.approved_amount),
                    r.pending_count, senToPlainRm(r.pending_amount),
                    r.rejected_count,
                  ]),
                  `claims-report-${year}.csv`
                );
              }}
            />
          </Suspense>
        )}
      </div>
    </div>
  );
}
