import { useTranslation } from 'react-i18next';
import { Loader2, Search, X } from 'lucide-react';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import type { Employee } from '@/types';

export function AddTeamMemberModal({
  open,
  teamName,
  memberSearch,
  setMemberSearch,
  searchTruncated,
  shownCount,
  employeeTotal,
  canViewEmployees,
  loadingAvailableEmployees,
  availableEmployeesError,
  availableEmployeesErrorMessage,
  availableEmployees,
  addingEmployeeIds,
  onRefetch,
  onAddMember,
  onClose,
}: {
  open: boolean;
  teamName: string;
  memberSearch: string;
  setMemberSearch: (v: string) => void;
  searchTruncated: boolean;
  shownCount: number | undefined;
  employeeTotal: number | undefined;
  canViewEmployees: boolean;
  loadingAvailableEmployees: boolean;
  availableEmployeesError: boolean;
  availableEmployeesErrorMessage: string;
  availableEmployees: Employee[];
  addingEmployeeIds: Set<string>;
  onRefetch: () => void;
  onAddMember: (employeeId: string, role: 'lead' | 'member') => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
      <Modal
        open={open}
        onClose={() => {
          if (addingEmployeeIds.size === 0) {
            onClose();
          }
        }}
        title={t('teams.addMemberTo', { name: teamName || t('teams.title') })}
        maxWidth="max-w-lg"
        footer={
          <div className="flex justify-end">
            <button type="button" onClick={onClose} className="btn-primary w-full sm:w-auto">
              {t('common.done')}
            </button>
          </div>
        }
      >
        <div className="space-y-3">
          <div className="relative">
            <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-500 dark:text-slate-400 pointer-events-none" aria-hidden="true" />
            <input
              type="text"
              value={memberSearch}
              onChange={(e) => setMemberSearch(e.target.value)}
              aria-label={t('teams.searchEmployees')}
              className="form-input pl-9 pr-11"
              placeholder={t('teams.searchEmployees')}
            />
            {memberSearch && (
              <button
                type="button"
                onClick={() => setMemberSearch('')}
                aria-label={t('common.clear')}
                className="absolute right-0.5 top-1/2 -translate-y-1/2 min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-md text-gray-500 dark:text-slate-400 hover:text-gray-700 dark:hover:text-slate-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            )}
          </div>
          {searchTruncated && (
            <p className="text-xs text-gray-500 dark:text-slate-400 tabular-nums">
              {t('employees.showingPartial', { shown: shownCount, total: employeeTotal })}
            </p>
          )}
          <div className="sm:max-h-80 sm:overflow-y-auto divide-y divide-gray-100 dark:divide-slate-800 border border-gray-200 dark:border-slate-800 rounded-lg">
            {!canViewEmployees ? (
              <div className="p-6 text-center text-sm text-gray-500 dark:text-slate-400">
                {t('teams.employeeDirectoryRequired')}
              </div>
            ) : loadingAvailableEmployees ? (
              <div
                role="status"
                aria-busy="true"
                aria-label={t('common.loading')}
                className="p-4 space-y-3"
              >
                {[0, 1, 2].map((i) => (
                  <div key={i} className="flex items-center justify-between gap-3">
                    <div className="flex-1 space-y-1.5">
                      <Skeleton className="h-4 w-2/5" />
                      <Skeleton className="h-3 w-3/5" />
                    </div>
                    <Skeleton className="h-8 w-24 rounded-lg" />
                  </div>
                ))}
              </div>
            ) : availableEmployeesError ? (
              <div className="p-6 text-center space-y-2">
                <p role="alert" className="text-sm text-red-600 dark:text-red-400">
                  {availableEmployeesErrorMessage}
                </p>
                <button type="button" onClick={() => onRefetch()} className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-3 sm:!text-xs">
                  {t('common.retry')}
                </button>
              </div>
            ) : availableEmployees.length === 0 ? (
              <div className="p-4">
                <EmptyState compact title={memberSearch ? t('employees.noMatch') : t('teams.allInTeam')} />
              </div>
            ) : (
              availableEmployees.map((emp) => {
                const isBusy = addingEmployeeIds.has(emp.id);
                return (
                  <div key={emp.id} className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2 px-4 py-3 hover:bg-[var(--surface-subtle)]">
                    <div className="min-w-0">
                      <p className="text-sm font-medium text-[var(--foreground)] truncate">{emp.full_name}</p>
                      <p className="text-xs text-[var(--muted-foreground)] truncate">
                        {emp.employee_number}
                        {emp.department ? ` \u2022 ${emp.department}` : ''}
                        {emp.designation ? ` \u2022 ${emp.designation}` : ''}
                      </p>
                    </div>
                    <div className="grid grid-cols-2 sm:flex sm:items-center gap-2 shrink-0">
                      <button
                        type="button"
                        onClick={() => {
                          onAddMember(emp.id, 'lead');
                        }}
                        disabled={isBusy}
                        className="min-h-11 sm:min-h-8 inline-flex items-center justify-center text-xs px-3 py-2 sm:py-1.5 rounded-lg border border-gray-200 dark:border-slate-700 text-gray-700 dark:text-slate-200 hover:bg-gray-100 dark:hover:bg-slate-800 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                      >
                        {t('teams.addAsLead')}
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          onAddMember(emp.id, 'member');
                        }}
                        disabled={isBusy}
                        className="min-h-11 sm:min-h-8 inline-flex items-center justify-center gap-1 text-xs px-3 py-2 sm:py-1.5 rounded-lg bg-gray-900 dark:bg-slate-100 text-white dark:text-slate-900 hover:bg-gray-800 dark:hover:bg-white disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                      >
                        {isBusy && <Loader2 className="w-3 h-3 animate-spin" aria-hidden="true" />}
                        {t('common.add')}
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      </Modal>
  );
}
