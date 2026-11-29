import type { TFunction } from 'i18next';
import type { PayrollEntryWithEmployee } from '@/types';

export const MONTH_VALUES = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

export type EntryKind = 'monthly_allowance' | 'other_earning' | 'deduction';

export function getEntryKind(entry: Pick<PayrollEntryWithEmployee, 'category' | 'item_type'>): EntryKind {
  if (entry.category === 'earning' && ['allowance', 'monthly_allowance'].includes(entry.item_type)) {
    return 'monthly_allowance';
  }
  return entry.category === 'deduction' ? 'deduction' : 'other_earning';
}

export function getEntryKindLabel(entry: Pick<PayrollEntryWithEmployee, 'category' | 'item_type'>, t: TFunction) {
  return t(`payroll.process.entryKinds.${getEntryKind(entry)}`);
}

export function formatEntryItemType(itemType: string, t: TFunction): string {
  return t(`payroll.process.itemTypes.${itemType}`, { defaultValue: itemType });
}

