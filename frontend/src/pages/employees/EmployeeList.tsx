import { lazy, Suspense, useState, useMemo, useEffect } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Plus, Search, Pencil, Trash2, AlertTriangle, Upload, X, Users } from 'lucide-react';
import { useNavigate, useSearchParams } from 'react-router';
import { getEmployees, deleteEmployee } from '@/api/employees';
import { formatMYR, formatDate } from '@/lib/utils';
import { DataTable, type Column } from '@/components/ui/DataTable';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { PageHeader } from '@/components/ui/PageHeader';
import type { DashboardSummary, Employee } from '@/types';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
const EmployeeProfile = lazy(() =>
  import('./EmployeeProfileDrawer').then((m) => ({ default: m.EmployeeProfile }))
);
import { EmployeeFormModal } from './EmployeeFormModal';

const getColumns = (t: (key: string) => string): Column<Employee>[] => [
  {
    key: 'employee',
    primary: true,
    header: t('employees.columns.employee'),
    render: (emp) => (
      <div className="min-w-0">
        <div className="font-medium text-gray-900 dark:text-slate-100 truncate">{emp.full_name}</div>
        <div className="text-xs text-gray-500 dark:text-slate-400">{emp.employee_number}</div>
      </div>
    ),
    summaryRender: (emp) => (
      <div>
        <div className="font-semibold text-base text-gray-900 dark:text-slate-100">{emp.full_name}</div>
        <div className="text-gray-500 dark:text-slate-400">{emp.employee_number}</div>
      </div>
    ),
  },
  {
    key: 'department',
    header: t('employees.columns.department'),
    render: (emp) => <span className="text-gray-600 dark:text-slate-300">{emp.department || '-'}</span>,
  },
  {
    key: 'designation',
    header: t('employees.columns.designation'),
    render: (emp) => <span className="text-gray-600 dark:text-slate-300">{emp.designation || '-'}</span>,
  },
  {
    key: 'joined',
    hideOnMobile: true,
    header: t('employees.columns.joined'),
    render: (emp) => <span className="text-gray-600 dark:text-slate-300 whitespace-nowrap">{formatDate(emp.date_joined)}</span>,
  },
  {
    key: 'salary',
    header: t('employees.columns.salary'),
    align: 'right',
    render: (emp) => <span className="font-medium text-gray-900 dark:text-slate-100 tabular-nums whitespace-nowrap">{formatMYR(emp.basic_salary)}</span>,
  },
  {
    key: 'status',
    header: t('employees.columns.status'),
    align: 'center',
    render: (emp) => (
      <span
        className={`inline-flex px-2.5 py-0.5 rounded-full text-xs font-medium whitespace-nowrap ${
          emp.archived_at
            ? 'bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-200'
            : emp.is_active
              ? 'bg-green-50 text-green-700 dark:bg-emerald-500/15 dark:text-emerald-300'
              : 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300'
        }`}
      >
        {emp.archived_at ? t('employees.archived') : emp.is_active ? t('common.active') : t('common.inactive')}
      </span>
    ),
  },
];

type StatusFilter = 'all' | 'active' | 'inactive';

function normalizeStatusFilter(raw: string | null): StatusFilter {
  return raw === 'active' || raw === 'inactive' ? raw : 'all';
}

export function EmployeeList() {
  const { t } = useTranslation();
  const toast = useToast();
  const { can } = usePermissions();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const canViewPayroll = can('view_payroll');
  const canManageEmployees = can('manage_employees');
  const canImportEmployees = can('import_employees');
  const queryClient = useQueryClient();
  const [searchInput, setSearchInput] = useState(() => searchParams.get('q') ?? '');
  const [search, setDebouncedSearch] = useState(() => searchParams.get('q') ?? '');
  const [statusFilter, setStatusFilterState] = useState<StatusFilter>(() =>
    normalizeStatusFilter(searchParams.get('status')),
  );
  const [department, setDepartmentState] = useState(() => searchParams.get('department') ?? '');
  const [page, setPageState] = useState(() => Math.max(1, Number(searchParams.get('page')) || 1));
  const [showCreate, setShowCreate] = useState(false);
  const [editingEmployee, setEditingEmployee] = useState<Employee | null>(null);
  const [deletingEmployee, setDeletingEmployee] = useState<Employee | null>(null);
  const perPage = 20;

  useEffect(() => {
    const urlStatus = normalizeStatusFilter(searchParams.get('status'));
    const urlDepartment = searchParams.get('department') ?? '';
    const urlPage = Math.max(1, Number(searchParams.get('page')) || 1);
    setStatusFilterState(urlStatus);
    setDepartmentState(urlDepartment);
    setPageState(urlPage);
  }, [searchParams]);

  const updateUrlParams = (overrides: {
    q?: string;
    status?: StatusFilter;
    department?: string;
    page?: number;
  }) => {
    const nextQ = overrides.q !== undefined ? overrides.q : search;
    const nextStatus = overrides.status !== undefined ? overrides.status : statusFilter;
    const nextDept = overrides.department !== undefined ? overrides.department : department;
    const nextPage = overrides.page !== undefined ? overrides.page : page;
    const params = new URLSearchParams(searchParams);
    if (nextQ) params.set('q', nextQ);
    else params.delete('q');
    if (nextStatus !== 'all') params.set('status', nextStatus);
    else params.delete('status');
    if (nextDept) params.set('department', nextDept);
    else params.delete('department');
    if (nextPage > 1) params.set('page', String(nextPage));
    else params.delete('page');
    setSearchParams(params, { replace: true });
  };

  useEffect(() => {
    if (searchInput === search) return;
    if (!searchInput) {
      setDebouncedSearch('');
      setPageState(1);
      const params = new URLSearchParams(searchParams);
      params.delete('q');
      params.delete('page');
      setSearchParams(params, { replace: true });
      return;
    }
    const timer = window.setTimeout(() => {
      setDebouncedSearch(searchInput);
      setPageState(1);
      const params = new URLSearchParams(searchParams);
      params.set('q', searchInput);
      params.delete('page');
      setSearchParams(params, { replace: true });
    }, 250);
    return () => window.clearTimeout(timer);
  }, [search, searchInput, searchParams, setSearchParams]);

  const setSearch = (val: string) => {
    setSearchInput(val);
  };

  const setStatusFilter = (next: StatusFilter) => {
    setStatusFilterState(next);
    setPageState(1);
    updateUrlParams({ status: next, page: 1 });
  };

  const setDepartment = (next: string) => {
    setDepartmentState(next);
    setPageState(1);
    updateUrlParams({ department: next, page: 1 });
  };

  const clearAllFilters = () => {
    setSearchInput('');
    setDebouncedSearch('');
    setStatusFilterState('all');
    setDepartmentState('');
    setPageState(1);
    const params = new URLSearchParams(searchParams);
    params.delete('q');
    params.delete('status');
    params.delete('department');
    params.delete('page');
    setSearchParams(params, { replace: true });
  };

  const setPage = (p: number) => {
    setPageState(p);
    updateUrlParams({ page: p });
  };

  const filteredColumns = useMemo(
    () => {
      const cols = getColumns(t);
      return canViewPayroll ? cols : cols.filter((c) => c.key !== 'salary');
    },
    [canViewPayroll, t],
  );

  const isActiveParam =
    statusFilter === 'active' ? true : statusFilter === 'inactive' ? false : undefined;

  const { data, isLoading, isFetching, isError, error, refetch } = useQuery({
    queryKey: ['employees', { search, department, statusFilter, page, perPage }],
    queryFn: () =>
      getEmployees({
        search: search || undefined,
        department: department || undefined,
        is_active: isActiveParam,
        page,
        per_page: perPage,
      }),
    placeholderData: keepPreviousData,
  });

  const departmentOptions = useMemo(() => {
    const names = new Set<string>();
    const cachedSummary =
      queryClient.getQueryData<DashboardSummary>(['dashboard-summary', 7]) ??
      queryClient.getQueryData<DashboardSummary>(['dashboard-summary', 14]) ??
      queryClient.getQueryData<DashboardSummary>(['dashboard-summary', 30]);
    cachedSummary?.departments?.forEach((d) => {
      if (d.department && d.department !== 'Unassigned') names.add(d.department);
    });
    data?.data?.forEach((emp) => {
      if (emp.department) names.add(emp.department);
    });
    if (department) names.add(department);
    return Array.from(names).sort((a, b) => a.localeCompare(b));
  }, [data?.data, department, queryClient]);

  const hasActiveFilters = Boolean(search || department || statusFilter !== 'all');

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteEmployee(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['employees'] });
      queryClient.invalidateQueries({ queryKey: ['employees-picker'] });
      toast.success(t('employees.deleteSuccess'));
      setDeletingEmployee(null);
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, t('employees.deleteFailed')));
    },
  });

  return (
    <div>
      <PageHeader
        title={t('employees.title')}
        subtitle={
          data?.total !== undefined
            ? t('ux.employeesFilter.countSummary', { count: data.total })
            : undefined
        }
        actions={
          (canImportEmployees || canManageEmployees) ? (
            <div className="grid grid-cols-2 sm:flex sm:flex-row gap-2 w-full sm:w-auto">
              {canImportEmployees && (
                <button
                  type="button"
                  onClick={() => navigate('/employees/import')}
                  className="btn-secondary w-full sm:w-auto"
                >
                  <Upload className="w-4 h-4" aria-hidden="true" />
                  {t('common.import')}
                </button>
              )}
              {canManageEmployees && (
                <button
                  type="button"
                  onClick={() => setShowCreate(true)}
                  className="btn-primary w-full sm:w-auto"
                >
                  <Plus className="w-4 h-4" aria-hidden="true" />
                  {t('employees.add')}
                </button>
              )}
            </div>
          ) : undefined
        }
      />

      {/* Search & Filters */}
      <div className="space-y-3 mb-6">
        <div className="flex flex-col sm:flex-row sm:items-center gap-2.5">
          <div className="relative flex-1 min-w-0">
            <Search className="absolute left-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-400 dark:text-slate-500 pointer-events-none" aria-hidden="true" />
            <input
              type="text"
              data-search-input
              placeholder={t('employees.pickerPlaceholder')}
              aria-label={t('employees.pickerPlaceholder')}
              value={searchInput}
              onChange={(e) => setSearch(e.target.value)}
              className="form-input pl-10 pr-11 py-2.5"
            />
            {searchInput && (
              <button
                type="button"
                onClick={() => setSearch('')}
                aria-label={t('common.clear')}
                title={t('common.clear')}
                className="absolute right-1.5 top-1/2 -translate-y-1/2 min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-md text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200 transition-colors"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            )}
          </div>

          <div
            role="group"
            aria-label={t('employees.columns.status')}
            className="tab-group w-full sm:w-auto grid grid-cols-3 sm:inline-flex shrink-0"
          >
            {(
              [
                ['all', 'ux.employeesFilter.statusAll'],
                ['active', 'ux.employeesFilter.statusActive'],
                ['inactive', 'ux.employeesFilter.statusInactive'],
              ] as const
            ).map(([key, labelKey]) => (
              <button
                key={key}
                type="button"
                aria-pressed={statusFilter === key}
                onClick={() => setStatusFilter(key)}
                className={`tab-item ${statusFilter === key ? 'tab-item-active' : ''}`}
              >
                {t(labelKey)}
              </button>
            ))}
          </div>

          {departmentOptions.length > 0 && (
            <select
              aria-label={t('employees.columns.department')}
              value={department}
              onChange={(e) => setDepartment(e.target.value)}
              className="form-input sm:w-48 shrink-0"
            >
              <option value="">{t('ux.employeesFilter.allDepartments')}</option>
              {departmentOptions.map((dept) => (
                <option key={dept} value={dept}>
                  {dept}
                </option>
              ))}
            </select>
          )}
        </div>

        {hasActiveFilters && (
          <div className="flex flex-wrap items-center gap-2 text-xs">
            {statusFilter !== 'all' && (
              <button
                type="button"
                onClick={() => setStatusFilter('all')}
                className="inline-flex min-h-11 sm:min-h-6 items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-0.5 text-[var(--foreground)] hover:border-[var(--border-strong)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                <span>
                  {t(
                    statusFilter === 'active'
                      ? 'ux.employeesFilter.statusActive'
                      : 'ux.employeesFilter.statusInactive',
                  )}
                </span>
                <X className="w-3 h-3" aria-hidden="true" />
              </button>
            )}
            {department && (
              <button
                type="button"
                onClick={() => setDepartment('')}
                className="inline-flex min-h-11 sm:min-h-6 items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-0.5 text-[var(--foreground)] hover:border-[var(--border-strong)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                <span>{t('ux.employeesFilter.departmentChip', { department })}</span>
                <X className="w-3 h-3" aria-hidden="true" />
              </button>
            )}
            <button
              type="button"
              onClick={clearAllFilters}
              className="min-h-11 sm:min-h-6 px-2 text-xs font-medium text-[var(--accent-1)] hover:underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            >
              {t('ux.table.clearFilters')}
            </button>
          </div>
        )}
      </div>

      {isError ? (
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('employees.loadFailed')}
            description={getErrorMessage(error, t('employees.loadFailed'))}
            action={
              <button type="button" onClick={() => refetch()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : (
        <div className={isFetching && !isLoading ? 'opacity-65 transition-opacity' : ''}>
          <DataTable
            columns={filteredColumns}
            data={data?.data ?? []}
            total={data?.total}
            page={page}
            onPageChange={setPage}
            perPage={perPage}
            isLoading={isLoading}
            isFetching={isFetching && !isLoading}
            emptyIcon={<Users className="w-8 h-8 text-gray-300 dark:text-slate-600" aria-hidden="true" />}
            emptyMessage={hasActiveFilters ? t('employees.noMatch') : t('employees.empty')}
            emptyAction={
              hasActiveFilters ? (
                <button type="button" onClick={clearAllFilters} className="btn-secondary">
                  {t('ux.table.clearFilters')}
                </button>
              ) : canManageEmployees ? (
                <button type="button" onClick={() => setShowCreate(true)} className="btn-primary">
                  <Plus className="w-4 h-4" aria-hidden="true" />
                  {t('employees.add')}
                </button>
              ) : undefined
            }
            summaryTitle={(emp) => emp.full_name}
            renderSummary={(emp) => (
              <Suspense fallback={null}>
                <EmployeeProfile employeeId={emp.id} />
              </Suspense>
            )}
            renderSummaryFooter={
              canManageEmployees
                ? (emp, close) => (
                    <div className="flex flex-col-reverse sm:flex-row items-stretch sm:items-center justify-between gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          close();
                          setDeletingEmployee(emp);
                        }}
                        className="btn-secondary text-red-600 dark:text-red-400 border-red-200 dark:border-red-500/30 hover:bg-red-50 dark:hover:bg-red-500/15"
                      >
                        <Trash2 className="w-4 h-4" aria-hidden="true" />
                        {t('common.delete')}
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          close();
                          setEditingEmployee(emp);
                        }}
                        className="btn-primary"
                      >
                        <Pencil className="w-4 h-4" aria-hidden="true" />
                        {t('employees.editEmployee')}
                      </button>
                    </div>
                  )
                : undefined
            }
          />
        </div>
      )}

      {showCreate && (
        <EmployeeFormModal
          mode="create"
          onClose={() => setShowCreate(false)}
        />
      )}

      {editingEmployee && (
        <EmployeeFormModal
          mode="edit"
          employeeId={editingEmployee.id}
          onClose={() => setEditingEmployee(null)}
        />
      )}

      {/* Delete confirmation modal */}
      <Modal
        open={deletingEmployee !== null}
        onClose={() => { if (!deleteMutation.isPending) setDeletingEmployee(null); }}
        title={t('employees.deleteTitle')}
        footer={
          deletingEmployee ? (
            <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
              <button
                type="button"
                onClick={() => setDeletingEmployee(null)}
                disabled={deleteMutation.isPending}
                className="btn-secondary"
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                onClick={() => deleteMutation.mutate(deletingEmployee.id)}
                disabled={deleteMutation.isPending}
                className="btn-danger"
              >
                {deleteMutation.isPending ? t('common.deleting') : t('employees.deleteTitle')}
              </button>
            </div>
          ) : undefined
        }
      >
        {deletingEmployee && (
          <div className="flex items-start gap-4 p-5 bg-red-50 dark:bg-red-500/10 rounded-xl border border-red-100 dark:border-red-500/30">
            <div className="w-10 h-10 rounded-full bg-red-100 dark:bg-red-500/20 flex items-center justify-center shrink-0">
              <AlertTriangle className="w-5 h-5 text-red-600 dark:text-red-400" aria-hidden="true" />
            </div>
            <div className="min-w-0">
              <p className="text-sm font-semibold text-red-800 dark:text-red-300">{t('employees.deleteWarning')}</p>
              <p className="text-sm text-red-700 dark:text-red-300/90 mt-1.5 leading-relaxed break-words">
                <Trans
                  i18nKey="employees.deleteBody"
                  values={{ name: deletingEmployee.full_name, number: deletingEmployee.employee_number }}
                  components={{ b: <span className="font-semibold" /> }}
                />
              </p>
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
}
