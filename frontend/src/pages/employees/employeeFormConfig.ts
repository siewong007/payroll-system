import { FALLBACK_BANKS } from '@/lib/codeFallbacks';
import { parseRmToSen } from '@/lib/utils';
import type { CreateEmployeeRequest, Employee } from '@/types';

export const BANKS = FALLBACK_BANKS.map((b) => b.label);

/**
 * The edit modal also drives the employment lifecycle, which `CreateEmployeeRequest`
 * has no fields for — a new hire is not resigned.
 */
export type EmployeeFormState = CreateEmployeeRequest & {
  confirmation_date?: string;
  date_resigned?: string;
  resignation_reason?: string;
  salary_effective_date?: string;
  salary_change_reason?: string;
};

export function parseOptionalMoneyToSen(value: string, zeroOnEmpty: boolean): number | undefined {
  if (!value.trim()) {
    return zeroOnEmpty ? 0 : undefined;
  }
  const sen = parseRmToSen(value);
  if (sen === null) {
    return zeroOnEmpty ? 0 : undefined;
  }
  return sen;
}

export function employeeToForm(emp: Employee): {
  form: EmployeeFormState;
  salaryDisplay: string;
  hourlyRateDisplay: string;
  dailyRateDisplay: string;
  zakatDisplay: string;
  ptptnDisplay: string;
  tabungHajiDisplay: string;
  bikDisplay: string;
  volaDisplay: string;
} {
  return {
    form: {
      employee_number: emp.employee_number,
      full_name: emp.full_name,
      ic_number: emp.ic_number ?? undefined,
      passport_number: emp.passport_number ?? undefined,
      date_of_birth: emp.date_of_birth ?? undefined,
      gender: emp.gender ?? undefined,
      race: emp.race ?? undefined,
      nationality: emp.nationality ?? undefined,
      marital_status: emp.marital_status ?? undefined,
      email: emp.email ?? undefined,
      phone: emp.phone ?? undefined,
      address_line1: emp.address_line1 ?? undefined,
      address_line2: emp.address_line2 ?? undefined,
      city: emp.city ?? undefined,
      state: emp.state ?? undefined,
      postcode: emp.postcode ?? undefined,
      department: emp.department ?? undefined,
      designation: emp.designation ?? undefined,
      cost_centre: emp.cost_centre ?? undefined,
      branch: emp.branch ?? undefined,
      employment_type: emp.employment_type,
      date_joined: emp.date_joined,
      probation_start: emp.probation_start ?? undefined,
      probation_end: emp.probation_end ?? undefined,
      confirmation_date: emp.confirmation_date ?? undefined,
      basic_salary: emp.basic_salary,
      hourly_rate: emp.hourly_rate ?? undefined,
      daily_rate: emp.daily_rate ?? undefined,
      bank_name: emp.bank_name ?? undefined,
      bank_account_number: emp.bank_account_number ?? undefined,
      bank_account_type: emp.bank_account_type ?? undefined,
      tax_identification_number: emp.tax_identification_number ?? undefined,
      epf_number: emp.epf_number ?? undefined,
      socso_number: emp.socso_number ?? undefined,
      eis_number: emp.eis_number ?? undefined,
      epf_category: emp.epf_category ?? undefined,
      lindung_24h_opted_out: emp.lindung_24h_opted_out,
      socso_prior_contributor: emp.socso_prior_contributor,
      eis_prior_contributor: emp.eis_prior_contributor,
      residency_status: emp.residency_status,
      working_spouse: emp.working_spouse ?? undefined,
      num_children: emp.num_children ?? undefined,
      is_tax_resident: emp.is_tax_resident,
      is_disabled: emp.is_disabled,
      spouse_disabled: emp.spouse_disabled,
      num_disabled_children: emp.num_disabled_children,
      num_children_18_plus_edu: emp.num_children_18_plus_edu,
      bik_monthly_sen: emp.bik_monthly_sen,
      vola_monthly_sen: emp.vola_monthly_sen,
      is_muslim: emp.is_muslim ?? undefined,
      zakat_eligible: emp.zakat_eligible ?? undefined,
      zakat_monthly_amount: emp.zakat_monthly_amount ?? undefined,
      ptptn_monthly_amount: emp.ptptn_monthly_amount ?? undefined,
      tabung_haji_amount: emp.tabung_haji_amount ?? undefined,
      payroll_group_id: emp.payroll_group_id ?? undefined,
      manager_id: emp.manager_id ?? undefined,
      salary_group: emp.salary_group ?? undefined,
      is_active: emp.is_active ?? undefined,
      date_resigned: emp.date_resigned ?? undefined,
      resignation_reason: emp.resignation_reason ?? undefined,
    },
    salaryDisplay: (emp.basic_salary / 100).toFixed(2),
    hourlyRateDisplay: emp.hourly_rate ? (emp.hourly_rate / 100).toFixed(2) : '',
    dailyRateDisplay: emp.daily_rate ? (emp.daily_rate / 100).toFixed(2) : '',
    zakatDisplay: emp.zakat_monthly_amount ? (emp.zakat_monthly_amount / 100).toFixed(2) : '',
    ptptnDisplay: emp.ptptn_monthly_amount ? (emp.ptptn_monthly_amount / 100).toFixed(2) : '',
    tabungHajiDisplay: emp.tabung_haji_amount ? (emp.tabung_haji_amount / 100).toFixed(2) : '',
    bikDisplay: emp.bik_monthly_sen ? (emp.bik_monthly_sen / 100).toFixed(2) : '',
    volaDisplay: emp.vola_monthly_sen ? (emp.vola_monthly_sen / 100).toFixed(2) : '',
  };
}
