import { formatMYR, monthName } from '@/lib/format';

export const fmt = formatMYR;
export const monthShort = (month: number) => monthName(month, 'short');

export type ReportTab = 'payroll' | 'department' | 'statutory' | 'leave' | 'claims' | 'ea_form';
export type StatutoryFileType = 'epf' | 'socso' | 'eis' | 'pcb';
