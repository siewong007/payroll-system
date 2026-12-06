import type { CodeItem } from '@/types';

function makeFallback(group_code: string, code: string, label: string, sort_order: number): CodeItem {
  return {
    id: `fallback-${group_code}-${code}`,
    company_id: null,
    group_code,
    code,
    label,
    labels_i18n: {},
    metadata: {},
    sort_order,
    is_system: true,
    is_active: true,
    effective_from: null,
    effective_to: null,
    created_by: null,
    updated_by: null,
    created_at: '',
    updated_at: '',
  };
}

export const FALLBACK_BANKS: CodeItem[] = [
  ['MBB', 'Maybank'],
  ['CIMB', 'CIMB Bank'],
  ['PBB', 'Public Bank'],
  ['RHB', 'RHB Bank'],
  ['HLB', 'Hong Leong Bank'],
  ['AMB', 'AmBank'],
  ['BIMB', 'Bank Islam'],
  ['BKRM', 'Bank Rakyat'],
  ['ABMB', 'Alliance Bank'],
  ['AFFIN', 'Affin Bank'],
  ['BSN', 'BSN'],
  ['OCBC', 'OCBC Bank'],
  ['SCB', 'Standard Chartered'],
  ['HSBC', 'HSBC'],
  ['UOB', 'UOB'],
  ['AGRO', 'Agro Bank'],
  ['BMMB', 'Bank Muamalat'],
  ['MBSB', 'MBSB Bank'],
  ['ARBM', 'Al Rajhi Bank'],
].map(([code, label], idx) => makeFallback('MY_BANK', code, label, (idx + 1) * 10));

export const FALLBACK_STATES: CodeItem[] = [
  ['MY-01', 'Johor'],
  ['MY-02', 'Kedah'],
  ['MY-03', 'Kelantan'],
  ['MY-04', 'Melaka'],
  ['MY-05', 'Negeri Sembilan'],
  ['MY-06', 'Pahang'],
  ['MY-08', 'Perak'],
  ['MY-09', 'Perlis'],
  ['MY-07', 'Pulau Pinang'],
  ['MY-12', 'Sabah'],
  ['MY-13', 'Sarawak'],
  ['MY-10', 'Selangor'],
  ['MY-11', 'Terengganu'],
  ['MY-14', 'W.P. Kuala Lumpur'],
  ['MY-15', 'W.P. Labuan'],
  ['MY-16', 'W.P. Putrajaya'],
].map(([code, label], idx) => makeFallback('MY_STATE', code, label, (idx + 1) * 10));

export const FALLBACK_CLAIM_CATEGORIES: CodeItem[] = [
  ['TRANSPORT', 'Transport'],
  ['MEALS', 'Meals'],
  ['ACCOMMODATION', 'Accommodation'],
  ['OFFICE_EXPENSES', 'Office Expenses'],
  ['MEDICAL', 'Medical'],
  ['TRAINING', 'Training'],
  ['ENTERTAINMENT', 'Entertainment'],
  ['OTHER', 'Other'],
].map(([code, label], idx) => makeFallback('CLAIM_CATEGORY', code, label, (idx + 1) * 10));

export const FALLBACK_LETTER_TYPES: CodeItem[] = [
  ['general', 'General'],
  ['welcome', 'Welcome'],
  ['offer', 'Offer Letter'],
  ['appointment', 'Appointment Letter'],
  ['warning', 'Warning Letter'],
  ['termination', 'Termination Letter'],
  ['promotion', 'Promotion Letter'],
].map(([code, label], idx) => makeFallback('LETTER_TYPE', code, label, (idx + 1) * 10));

export const FALLBACK_TEAM_TAGS: CodeItem[] = [
  ['general', 'General'],
  ['engineering', 'Engineering'],
  ['sales', 'Sales'],
  ['marketing', 'Marketing'],
  ['support', 'Support'],
  ['corporate', 'Corporate'],
  ['project', 'Project'],
].map(([code, label], idx) => makeFallback('TEAM_TAG', code, label, (idx + 1) * 10));

export const FALLBACK_CODE_ITEMS_BY_GROUP: Record<string, CodeItem[]> = {
  MY_BANK: FALLBACK_BANKS,
  MY_STATE: FALLBACK_STATES,
  CLAIM_CATEGORY: FALLBACK_CLAIM_CATEGORIES,
  LETTER_TYPE: FALLBACK_LETTER_TYPES,
  TEAM_TAG: FALLBACK_TEAM_TAGS,
};
