import type { TFunction } from 'i18next';
import type { PayrollSummaryRow, DepartmentPayrollRow, StatutoryReportRow } from '@/api/reports';
import type { Column } from '@/components/ui/DataTable';
import { formatNumber } from '@/lib/format';
import { fmt } from './reportConfig';

export const payrollColumns = (t: TFunction): Column<PayrollSummaryRow>[] => [
  {
    key: 'period',
    header: t('reports.cols.period'),
    primary: true,
    sortValue: (r) => r.period,
    render: (r) => (
      <span className="font-semibold text-gray-900 dark:text-slate-100 whitespace-nowrap">{r.period}</span>
    ),
  },
  {
    key: 'employees',
    header: t('reports.cols.employees'),
    align: 'right',
    sortValue: (r) => r.employee_count,
    render: (r) => <span className="tabular-nums">{formatNumber(r.employee_count)}</span>,
  },
  {
    key: 'gross',
    header: t('reports.cols.gross'),
    align: 'right',
    sortValue: (r) => r.total_gross,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_gross)}</span>,
  },
  {
    key: 'net',
    header: t('reports.cols.net'),
    align: 'right',
    sortValue: (r) => r.total_net,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_net)}</span>,
  },
  {
    key: 'epf_ee',
    hideOnMobile: true,
    header: t('reports.cols.epfEe'),
    align: 'right',
    sortValue: (r) => r.total_epf_employee,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_epf_employee)}</span>,
  },
  {
    key: 'epf_er',
    hideOnMobile: true,
    header: t('reports.cols.epfEr'),
    align: 'right',
    sortValue: (r) => r.total_epf_employer,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_epf_employer)}</span>,
  },
  {
    key: 'socso',
    hideOnMobile: true,
    header: t('reports.cols.socso'),
    align: 'right',
    sortValue: (r) => r.total_socso_employee + r.total_socso_employer,
    render: (r) => (
      <span className="tabular-nums whitespace-nowrap">
        {fmt(r.total_socso_employee + r.total_socso_employer)}
      </span>
    ),
  },
  {
    key: 'lindung_24h',
    hideOnMobile: true,
    header: t('payroll.fields.lindung24hShort'),
    align: 'right',
    sortValue: (r) => r.total_lindung_24h_employee ?? 0,
    render: (r) => (
      <span className="tabular-nums whitespace-nowrap">{fmt(r.total_lindung_24h_employee ?? 0)}</span>
    ),
  },
  {
    key: 'pcb',
    hideOnMobile: true,
    header: t('reports.cols.pcb'),
    align: 'right',
    sortValue: (r) => r.total_pcb,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_pcb)}</span>,
  },
  {
    key: 'cp38',
    hideOnMobile: true,
    header: 'CP38', // i18n-ok: Malaysian statutory form code
    align: 'right',
    sortValue: (r) => r.total_cp38 ?? 0,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_cp38 ?? 0)}</span>,
  },
  {
    key: 'cost',
    header: t('reports.cols.totalCost'),
    align: 'right',
    sortValue: (r) => r.total_employer_cost,
    render: (r) => (
      <span className="font-semibold tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
        {fmt(r.total_employer_cost)}
      </span>
    ),
  },
];

export const deptColumns = (t: TFunction): Column<DepartmentPayrollRow>[] => [
  {
    key: 'department',
    header: t('common.department'),
    primary: true,
    sortValue: (r) => r.department || t('common.unassigned'),
    render: (r) => (
      <span className="font-semibold text-gray-900 dark:text-slate-100">
        {r.department || t('common.unassigned')}
      </span>
    ),
  },
  {
    key: 'employees',
    header: t('reports.cols.employees'),
    align: 'right',
    sortValue: (r) => r.employee_count,
    render: (r) => <span className="tabular-nums">{formatNumber(r.employee_count)}</span>,
  },
  {
    key: 'gross',
    header: t('reports.cols.totalGross'),
    align: 'right',
    sortValue: (r) => r.total_gross,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_gross)}</span>,
  },
  {
    key: 'net',
    header: t('reports.cols.totalNet'),
    align: 'right',
    sortValue: (r) => r.total_net,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.total_net)}</span>,
  },
  {
    key: 'cost',
    header: t('reports.cols.employerCost'),
    align: 'right',
    sortValue: (r) => r.total_employer_cost,
    render: (r) => (
      <span className="font-semibold tabular-nums whitespace-nowrap text-gray-900 dark:text-slate-100">
        {fmt(r.total_employer_cost)}
      </span>
    ),
  },
];

export const statutoryColumns = (t: TFunction): Column<StatutoryReportRow>[] => [
  {
    key: 'employee',
    header: t('common.employee'),
    primary: true,
    sortValue: (r) => r.employee_name,
    render: (r) => (
      <div>
        <div className="font-semibold text-gray-900 dark:text-slate-100">{r.employee_name}</div>
        <div className="text-xs text-gray-500 dark:text-slate-400">{r.employee_number}</div>
      </div>
    ),
  },
  {
    key: 'epf_no',
    hideOnMobile: true,
    header: t('reports.cols.epfNo'),
    sortValue: (r) => r.epf_number ?? '',
    render: (r) => (
      <span className="text-gray-600 dark:text-slate-300 tabular-nums whitespace-nowrap">
        {r.epf_number || '\u2014'}
      </span>
    ),
  },
  {
    key: 'gross',
    header: t('reports.cols.gross'),
    align: 'right',
    sortValue: (r) => r.gross_salary,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.gross_salary)}</span>,
  },
  {
    key: 'epf_ee',
    header: t('reports.cols.epfEe'),
    align: 'right',
    sortValue: (r) => r.epf_employee,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.epf_employee)}</span>,
  },
  {
    key: 'epf_er',
    hideOnMobile: true,
    header: t('reports.cols.epfEr'),
    align: 'right',
    sortValue: (r) => r.epf_employer,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.epf_employer)}</span>,
  },
  {
    key: 'socso_ee',
    hideOnMobile: true,
    header: t('reports.cols.socsoEe'),
    align: 'right',
    sortValue: (r) => r.socso_employee,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.socso_employee)}</span>,
  },
  {
    key: 'socso_er',
    hideOnMobile: true,
    header: t('reports.cols.socsoEr'),
    align: 'right',
    sortValue: (r) => r.socso_employer,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.socso_employer)}</span>,
  },
  {
    key: 'eis',
    hideOnMobile: true,
    header: t('reports.cols.eis'),
    align: 'right',
    sortValue: (r) => r.eis_employee + r.eis_employer,
    render: (r) => (
      <span className="tabular-nums whitespace-nowrap">{fmt(r.eis_employee + r.eis_employer)}</span>
    ),
  },
  {
    key: 'lindung24h',
    hideOnMobile: true,
    header: t('reports.cols.lindung24h'),
    align: 'right',
    sortValue: (r) => r.lindung_24h_employee,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.lindung_24h_employee)}</span>,
  },
  {
    key: 'pcb',
    header: t('reports.cols.pcb'),
    align: 'right',
    sortValue: (r) => r.pcb_amount,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.pcb_amount)}</span>,
  },
  {
    key: 'cp38',
    hideOnMobile: true,
    header: t('reports.cols.cp38'),
    align: 'right',
    sortValue: (r) => r.cp38_amount,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.cp38_amount)}</span>,
  },
  {
    key: 'zakat',
    hideOnMobile: true,
    header: t('reports.cols.zakat'),
    align: 'right',
    sortValue: (r) => r.zakat_amount,
    render: (r) => <span className="tabular-nums whitespace-nowrap">{fmt(r.zakat_amount)}</span>,
  },
];
