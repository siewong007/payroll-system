import api from './client';
import type {
  Company,
  CompanyStats,
  ThemeConfigResponse,
  UpdateCompanyRequest,
  UpdateThemeConfigRequest,
} from '@/types';

export async function getCompany(): Promise<Company> {
  const { data } = await api.get('/company');
  return data;
}

export async function updateCompany(req: UpdateCompanyRequest): Promise<Company> {
  const { data } = await api.put('/company', req);
  return data;
}

export async function getCompanyStats(): Promise<CompanyStats> {
  const { data } = await api.get('/company/stats');
  return data;
}

export async function getCompanyTheme(): Promise<ThemeConfigResponse> {
  const { data } = await api.get<ThemeConfigResponse>('/company/theme');
  return data;
}

export async function updateCompanyTheme(
  req: UpdateThemeConfigRequest,
): Promise<ThemeConfigResponse> {
  const { data } = await api.put<ThemeConfigResponse>('/company/theme', req);
  return data;
}
