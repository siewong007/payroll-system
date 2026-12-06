import { formatMYR, monthName } from '@/lib/format';

export const fmt = formatMYR;
export const monthShort = (month: number) => monthName(month, 'short');

export type ReportTab = 'payroll' | 'department' | 'statutory' | 'form_e' | 'cp22' | 'leave' | 'claims' | 'ea_form';
export type StatutoryFileType = 'epf' | 'socso' | 'eis' | 'lindung-24h' | 'pcb' | 'hrdf';
