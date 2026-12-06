import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Building2, ChevronLeft, ChevronRight, FileText, FolderCog, Pencil, Plus, Search, Trash2, User, X } from 'lucide-react';
import {
  createDocumentCategory,
  deleteDocumentCategory,
  getDocumentCategories,
  getDocuments,
  getExpiringDocuments,
  updateDocumentCategory,
} from '@/api/documents';
import { getEmployees } from '@/api/employees';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { usePermissions } from '@/hooks/usePermissions';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import { CreateDocumentModal } from './CreateDocumentModal';
import { EmployeeDocumentsModal } from './EmployeeDocumentsModal';
import { type DocsTarget, PER_PAGE } from './documentUtils';

export function DocumentsPage() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const { can, canAny } = usePermissions();
  const canManageDocs = can('manage_documents');
  const canViewEmployees = can('view_employees');
  const canMarkConfidential = canAny(['manage_employees', 'view_payroll']);
  const companyId = user?.company_id ?? null;
  const [search, setSearch] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [page, setPage] = useState(1);
  const [selectedTarget, setSelectedTarget] = useState<DocsTarget | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [showCategories, setShowCategories] = useState(false);
  const [catName, setCatName] = useState('');
  const [catDesc, setCatDesc] = useState('');
  const [editingCatId, setEditingCatId] = useState<string | null>(null);
  const toast = useToast();
  const confirmDialog = useConfirm();

  useEffect(() => {
    if (!search) {
      setDebouncedSearch('');
      return;
    }
    const timer = window.setTimeout(() => setDebouncedSearch(search), 250);
    return () => window.clearTimeout(timer);
  }, [search]);

  // `companyId` belongs in the key: the bare `['employees-select']` served the
  // previous tenant's roster after a company switch.
  const {
    data: employees,
    isLoading: loadingEmployees,
    isPlaceholderData: fetchingEmployees,
    isError: employeesError,
    error: employeesErrorObj,
    refetch: refetchEmployees,
  } = useQuery({
    queryKey: ['employees-select', companyId, debouncedSearch, page],
    queryFn: () => getEmployees({ search: debouncedSearch || undefined, page, per_page: PER_PAGE }),
    placeholderData: keepPreviousData,
    enabled: canViewEmployees,
  });

  const companyDocsSummary = useQuery({
    queryKey: ['documents', companyId, 'company-wide-summary'],
    queryFn: () => getDocuments({ company_wide: true, page: 1, per_page: 1 }),
  });

  const expiringSummary = useQuery({
    queryKey: ['documents', companyId, 'expiring-default'],
    queryFn: () => getExpiringDocuments(),
  });

  const { data: categoriesList = [] } = useQuery({
    queryKey: ['document-categories', 'all'],
    queryFn: () => getDocumentCategories(true),
    enabled: showCategories && canManageDocs,
  });

  const saveCategoryMutation = useMutation({
    mutationFn: async () => {
      const name = catName.trim();
      const desc = catDesc.trim();
      if (editingCatId) {
        return updateDocumentCategory(editingCatId, {
          name,
          description: desc || undefined,
          clear_description: !desc,
        });
      }
      return createDocumentCategory({ name, description: desc || undefined });
    },
    onSuccess: () => {
      toast.success(t(editingCatId ? 'documents.categoryUpdated' : 'documents.categoryCreated'));
      setCatName('');
      setCatDesc('');
      setEditingCatId(null);
      queryClient.invalidateQueries({ queryKey: ['document-categories'] });
    },
    onError: (err) => toast.error(getErrorMessage(err)),
  });

  const deleteCategoryMutation = useMutation({
    mutationFn: deleteDocumentCategory,
    onSuccess: (res) => {
      toast.success(res.deactivated ? t('documents.categoryDeactivated') : t('documents.categoryDeleted'));
      queryClient.invalidateQueries({ queryKey: ['document-categories'] });
    },
    onError: (err) => toast.error(getErrorMessage(err)),
  });

  const companyWideCount = companyDocsSummary.data?.total ?? 0;

  const employeeList = employees?.data ?? [];
  const employeeTotal = employees?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(employeeTotal / PER_PAGE));

  return (
    <div>
      <PageHeader
        title={t('documents.title')}
        actions={
          canManageDocs ? (
            <div className="flex flex-wrap items-center gap-2 w-full sm:w-auto">
              <button
                type="button"
                onClick={() => setShowCategories(true)}
                className="btn-secondary w-full sm:w-auto"
              >
                <FolderCog className="w-4 h-4" aria-hidden="true" />
                {t('documents.manageCategories')}
              </button>
              <button
                type="button"
                onClick={() => setShowCreate(true)}
                className="btn-primary w-full sm:w-auto"
              >
                <Plus className="w-4 h-4" aria-hidden="true" />
                {t('documents.add')}
              </button>
            </div>
          ) : undefined
        }
      />

      {(expiringSummary.data?.length ?? 0) > 0 && (
        <div className="mb-4 rounded-xl border border-amber-200 dark:border-amber-500/30 bg-amber-50/70 dark:bg-amber-500/10 px-4 py-3 flex items-center gap-2.5 text-sm text-amber-800 dark:text-amber-200">
          <AlertTriangle className="w-4 h-4 shrink-0" aria-hidden="true" />
          <span>{t('documents.expiringSoonBanner', { count: expiringSummary.data?.length ?? 0 })}</span>
        </div>
      )}

      {/* Company-Wide Documents card */}
      <button
        type="button"
        onClick={() => setSelectedTarget({ type: 'company' })}
        className="card w-full mb-6 text-left hover:border-[var(--accent-1)]/50 transition-colors group focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
      >
        <div className="flex items-center justify-between gap-4">
          <div className="flex items-center gap-3.5 min-w-0">
            <div className="w-10 h-10 rounded-lg bg-[var(--accent-soft)] flex items-center justify-center text-[var(--accent-1)] shrink-0">
              <Building2 className="w-5 h-5" aria-hidden="true" />
            </div>
            <div className="min-w-0">
              <div className="font-semibold text-sm text-gray-900 dark:text-slate-100">
                {t('documents.companyWideTitle')}
              </div>
              <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5">
                {t('documents.companyWideSubtitle')}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {companyDocsSummary.isLoading ? (
              <Skeleton className="h-6 w-20 rounded-full" />
            ) : companyDocsSummary.isError ? (
              <AlertTriangle className="w-4 h-4 text-amber-500 dark:text-amber-400" aria-hidden="true" />
            ) : (
              <span className="text-xs font-medium px-2.5 py-1 rounded-full bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-200 tabular-nums">
                {t('documents.count', { count: companyWideCount })}
              </span>
            )}
            <ChevronRight className="w-4 h-4 text-gray-500 dark:text-slate-400 group-hover:text-gray-700 dark:group-hover:text-slate-200 transition-colors" aria-hidden="true" />
          </div>
        </div>
      </button>

      {canViewEmployees && (
        <>
          {/* Search */}
          <div className="relative mb-6 max-w-md">
            <Search className="absolute left-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-500 dark:text-slate-400 pointer-events-none" aria-hidden="true" />
            <input
              type="text"
              placeholder={t('documents.searchPlaceholder')}
              aria-label={t('documents.searchPlaceholder')}
              value={search}
              onChange={(e) => { setSearch(e.target.value); setPage(1); }}
              className="form-input pl-10 pr-11 py-2.5"
            />
            {search && (
              <button
                type="button"
                onClick={() => { setSearch(''); setPage(1); }}
                aria-label={t('common.clear')}
                title={t('common.clear')}
                className="absolute right-0.5 top-1/2 -translate-y-1/2 min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-md text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            )}
          </div>

          {/* Employee List */}
          {loadingEmployees ? (
            <div
              role="status"
              aria-busy="true"
              aria-label={t('common.loading')}
              className="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4"
            >
              {[0, 1, 2, 3, 4, 5].map((i) => (
                <div key={i} className="card flex items-center gap-3">
                  <Skeleton className="w-10 h-10 rounded-full shrink-0" />
                  <div className="flex-1 space-y-1.5">
                    <Skeleton className="h-4 w-2/3" />
                    <Skeleton className="h-3 w-1/3" />
                  </div>
                </div>
              ))}
            </div>
          ) : employeesError ? (
            <div className="card">
              <EmptyState
                icon={AlertTriangle}
                title={t('documents.loadFailed')}
                description={getErrorMessage(employeesErrorObj, t('documents.loadFailed'))}
                action={
                  <button type="button" onClick={() => refetchEmployees()} className="btn-primary">
                    {t('common.retry')}
                  </button>
                }
              />
            </div>
          ) : employeeList.length === 0 ? (
            <div className="card">
              <EmptyState
                compact
                icon={User}
                title={search ? t('employees.noMatch') : t('employees.empty')}
                action={
                  search ? (
                    <button
                      type="button"
                      onClick={() => { setSearch(''); setPage(1); }}
                      className="btn-secondary"
                    >
                      {t('reports.clearSearch')}
                    </button>
                  ) : undefined
                }
              />
            </div>
          ) : (
            <div className={`grid grid-cols-1 sm:grid-cols-2 md:grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4 ${fetchingEmployees ? 'opacity-75 transition-opacity' : ''}`}>
              {employeeList.map((emp) => (
                <button
                  type="button"
                  key={emp.id}
                  onClick={() => setSelectedTarget({ type: 'employee', id: emp.id, name: emp.full_name, number: emp.employee_number })}
                  className="card text-left hover:border-[var(--accent-1)]/50 transition-colors group focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <div className="flex items-center gap-3">
                    <div className="w-10 h-10 rounded-full bg-gray-100 dark:bg-slate-800 flex items-center justify-center text-gray-900 dark:text-slate-100 font-semibold text-sm group-hover:bg-gray-200 dark:group-hover:bg-slate-700 transition-colors shrink-0">
                      {emp.full_name.trim().split(/\s+/).filter(Boolean).map(n => n[0]).slice(0, 2).join('')}
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="font-medium text-sm text-gray-900 dark:text-slate-100 truncate">{emp.full_name}</div>
                      <div className="text-xs text-gray-500 dark:text-slate-400">{emp.employee_number}</div>
                    </div>
                    <FileText className="w-4 h-4 text-gray-400 dark:text-slate-500 group-hover:text-gray-600 dark:group-hover:text-slate-300 transition-colors shrink-0" aria-hidden="true" />
                  </div>
                  {emp.department && (
                    <div className="text-xs text-gray-500 dark:text-slate-400 mt-2 truncate">{emp.department}</div>
                  )}
                </button>
              ))}
            </div>
          )}

          {/* Paging — the roster is served a page at a time, so the count and the
              controls are what tell an admin the tail exists at all. */}
          {employeeTotal > PER_PAGE && (
            <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3 mt-6 text-sm text-gray-500 dark:text-slate-400 tabular-nums">
              <span>
                {t('common.showing', { from: (page - 1) * PER_PAGE + 1, to: Math.min(page * PER_PAGE, employeeTotal), total: employeeTotal })}
              </span>
              <div className="grid grid-cols-2 sm:flex sm:items-center gap-2">
                <button
                  type="button"
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  disabled={page <= 1}
                  className="min-h-11 sm:min-h-9 flex items-center justify-center gap-1 px-3 py-1.5 rounded-lg border border-gray-200 dark:border-slate-700 disabled:opacity-40 hover:bg-gray-50 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  <ChevronLeft className="w-4 h-4" aria-hidden="true" /> {t('common.previous')}
                </button>
                <button
                  type="button"
                  onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
                  disabled={page >= totalPages}
                  className="min-h-11 sm:min-h-9 flex items-center justify-center gap-1 px-3 py-1.5 rounded-lg border border-gray-200 dark:border-slate-700 disabled:opacity-40 hover:bg-gray-50 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                >
                  {t('common.next')} <ChevronRight className="w-4 h-4" aria-hidden="true" />
                </button>
              </div>
            </div>
          )}
        </>
      )}

      {/* Documents Modal (Company-Wide or Employee) */}
      {selectedTarget && (
        <EmployeeDocumentsModal
          target={selectedTarget}
          canManageDocs={canManageDocs}
          canMarkConfidential={canMarkConfidential}
          onClose={() => setSelectedTarget(null)}
        />
      )}

      {/* Create Document Modal */}
      {showCreate && canManageDocs && (
        <CreateDocumentModal
          canMarkConfidential={canMarkConfidential}
          onClose={() => setShowCreate(false)}
          onCreated={() => {
            setShowCreate(false);
            queryClient.invalidateQueries({ queryKey: ['documents'] });
          }}
        />
      )}

      {showCategories && canManageDocs && (
        <Modal
          open
          onClose={() => {
            setShowCategories(false);
            setEditingCatId(null);
            setCatName('');
            setCatDesc('');
          }}
          title={t('documents.manageCategories')}
          maxWidth="max-w-lg"
        >
          <div className="space-y-4">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (catName.trim()) saveCategoryMutation.mutate();
              }}
              className="space-y-2.5 rounded-xl border border-gray-200 dark:border-slate-800 p-3"
            >
              <input
                type="text"
                value={catName}
                onChange={(e) => setCatName(e.target.value)}
                placeholder={t('documents.categoryNamePlaceholder')}
                className="form-input"
                required
              />
              <input
                type="text"
                value={catDesc}
                onChange={(e) => setCatDesc(e.target.value)}
                placeholder={t('common.description')}
                className="form-input"
              />
              <div className="flex justify-end gap-2">
                {editingCatId && (
                  <button
                    type="button"
                    onClick={() => {
                      setEditingCatId(null);
                      setCatName('');
                      setCatDesc('');
                    }}
                    className="btn-secondary"
                  >
                    {t('common.cancel')}
                  </button>
                )}
                <button
                  type="submit"
                  disabled={!catName.trim() || saveCategoryMutation.isPending}
                  className="btn-primary"
                >
                  {editingCatId ? t('common.save') : t('common.add')}
                </button>
              </div>
            </form>

            <div className="divide-y divide-gray-100 dark:divide-slate-800 max-h-64 overflow-y-auto">
              {categoriesList.map((cat) => (
                <div key={cat.id} className="py-2.5 flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-sm font-medium text-gray-900 dark:text-slate-100 flex items-center gap-2">
                      <span className="truncate">{cat.name}</span>
                      {!cat.is_active && (
                        <span className="text-xs px-1.5 py-0.5 rounded bg-gray-100 dark:bg-slate-800 text-gray-500">
                          {t('common.inactive')}
                        </span>
                      )}
                    </div>
                    {cat.description && (
                      <p className="text-xs text-gray-500 dark:text-slate-400 truncate">{cat.description}</p>
                    )}
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={() => {
                        setEditingCatId(cat.id);
                        setCatName(cat.name);
                        setCatDesc(cat.description ?? '');
                      }}
                      aria-label={t('common.edit')}
                      className="p-1.5 text-gray-500 hover:text-[var(--accent-1)] rounded"
                    >
                      <Pencil className="w-4 h-4" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      disabled={deleteCategoryMutation.isPending}
                      onClick={async () => {
                        const ok = await confirmDialog({
                          description: t('documents.deleteCategoryConfirm'),
                          variant: 'danger',
                        });
                        if (ok) deleteCategoryMutation.mutate(cat.id);
                      }}
                      aria-label={t('common.delete')}
                      className="p-1.5 text-gray-500 hover:text-red-600 rounded"
                    >
                      <Trash2 className="w-4 h-4" aria-hidden="true" />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
