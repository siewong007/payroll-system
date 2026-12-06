import api from './client';
import type { DashboardSummary } from '@/types';

export interface ExpiringDocumentAlert {
  id: string;
  employee_id: string | null;
  employee_name: string | null;
  title: string;
  category: string | null;
  expiry_date: string;
  days_remaining: number;
}

export interface EndingProbationAlert {
  employee_id: string;
  employee_number: string;
  full_name: string;
  department: string | null;
  designation: string | null;
  date_joined: string;
  probation_end: string;
  days_remaining: number;
}

export interface HrComplianceAlerts {
  window_days: number;
  probation_window_days?: number;
  expiry_window_days?: number;
  expiring_documents: ExpiringDocumentAlert[];
  ending_probations: EndingProbationAlert[];
}

export async function getDashboardSummary(windowDays = 7): Promise<DashboardSummary> {
  const { data } = await api.get<DashboardSummary>('/dashboard/summary', {
    params: { window_days: windowDays },
  });
  return data;
}

export async function getHrComplianceAlerts(days?: number): Promise<HrComplianceAlerts> {
  const { data } = await api.get<HrComplianceAlerts>('/dashboard/hr-alerts', {
    params: days !== undefined ? { days } : undefined,
  });
  return data;
}
