import type { CreateEmployeeRequest, Employee } from '@/types';

export const BANKS = [
  'Maybank',
  'CIMB Bank',
  'Public Bank',
  'RHB Bank',
  'Hong Leong Bank',
  'AmBank',
  'Bank Islam',
  'Bank Rakyat',
  'Alliance Bank',
  'Affin Bank',
  'BSN',
  'OCBC Bank',
  'Standard Chartered',
  'HSBC',
  'UOB',
  'Agro Bank',
  'Bank Muamalat',
  'MBSB Bank',
  'Al Rajhi Bank',
];

/**
 * The edit modal also drives the employment lifecycle, which `CreateEmployeeRequest`
 * has no fields for — a new hire is not resigned.
 */
export type EmployeeFormState = CreateEmployeeRequest & {
  confirmation_date?: string;
  date_resigned?: string;
  resignation_reason?: string;
};

export function employeeToForm(emp: Employee): {
  form: EmployeeFormState;
  salaryDisplay: string;
  zakatDisplay: string;
  ptptnDisplay: string;
} {
  return {
    form: {
      employee_number: emp.employee_number,
      full_name: emp.full_name,
      ic_number: emp.ic_number ?? undefined,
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
      confirmation_date: emp.confirmation_date ?? undefined,
      basic_salary: emp.basic_salary,
      bank_name: emp.bank_name ?? undefined,
      bank_account_number: emp.bank_account_number ?? undefined,
      tax_identification_number: emp.tax_identification_number ?? undefined,
      epf_number: emp.epf_number ?? undefined,
      socso_number: emp.socso_number ?? undefined,
      eis_number: emp.eis_number ?? undefined,
      epf_category: emp.epf_category ?? undefined,
      lindung_24h_opted_out: emp.lindung_24h_opted_out,
      residency_status: emp.residency_status,
      working_spouse: emp.working_spouse ?? undefined,
      num_children: emp.num_children ?? undefined,
      is_muslim: emp.is_muslim ?? undefined,
      zakat_eligible: emp.zakat_eligible ?? undefined,
      zakat_monthly_amount: emp.zakat_monthly_amount ?? undefined,
      ptptn_monthly_amount: emp.ptptn_monthly_amount ?? undefined,
      payroll_group_id: emp.payroll_group_id ?? undefined,
      is_active: emp.is_active ?? undefined,
      date_resigned: emp.date_resigned ?? undefined,
      resignation_reason: emp.resignation_reason ?? undefined,
    },
    salaryDisplay: (emp.basic_salary / 100).toFixed(2),
    zakatDisplay: emp.zakat_monthly_amount ? (emp.zakat_monthly_amount / 100).toFixed(2) : '',
    ptptnDisplay: emp.ptptn_monthly_amount ? (emp.ptptn_monthly_amount / 100).toFixed(2) : '',
  };
}
