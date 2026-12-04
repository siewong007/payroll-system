import { useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, ArrowLeft, ChevronRight, Loader2, Plus, Tag, UserPlus, Users } from 'lucide-react';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import { getTeams, createTeam, updateTeam, deleteTeam, getTeamMembers, addTeamMember, removeTeamMember } from '@/api/teams';
import { getEmployees } from '@/api/employees';
import type { TeamWithCount, CreateTeamRequest, UpdateTeamRequest } from '@/types';
import { getTagStyle } from './teamStyles';
import { MemberRow } from './TeamMemberRow';
import { EditTeamModal } from './EditTeamModal';
import { AddTeamMemberModal } from './AddTeamMemberModal';

export function TeamsPage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const { can } = usePermissions();
  const canManageTeams = can('manage_teams');
  const canViewEmployees = can('view_employees');
  const queryClient = useQueryClient();
  const isLargeScreen = useMediaQuery('(min-width: 1024px)', true);
  const createFormId = useId();
  const editFormId = useId();
  const detailRef = useRef<HTMLDivElement>(null);

  const [selectedTeamId, setSelectedTeamId] = useState<string | null>(null);
  const [showCreateModal, setShowCreateModal] = useState(false);
  const [showEditModal, setShowEditModal] = useState(false);
  const [showAddMemberModal, setShowAddMemberModal] = useState(false);
  const [editingTeam, setEditingTeam] = useState<TeamWithCount | null>(null);
  const [memberSearch, setMemberSearch] = useState('');
  const [debouncedMemberSearch, setDebouncedMemberSearch] = useState('');
  const [removingEmployeeId, setRemovingEmployeeId] = useState<string | null>(null);
  const [addingEmployeeIds, setAddingEmployeeIds] = useState<Set<string>>(() => new Set());

  // Form state
  const [teamName, setTeamName] = useState('');
  const [teamDescription, setTeamDescription] = useState('');
  const [teamTag, setTeamTag] = useState('general');
  const [teamIsActive, setTeamIsActive] = useState(true);

  const {
    data: teams = [],
    isLoading,
    isError: teamsError,
    error: teamsErrorObj,
    refetch: refetchTeams,
  } = useQuery({
    queryKey: ['teams'],
    queryFn: getTeams,
  });

  const {
    data: members = [],
    isLoading: loadingMembers,
    isError: membersError,
    error: membersErrorObj,
    refetch: refetchMembers,
  } = useQuery({
    queryKey: ['team-members', selectedTeamId],
    queryFn: () => getTeamMembers(selectedTeamId!),
    enabled: !!selectedTeamId,
  });

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedMemberSearch(memberSearch), 250);
    return () => clearTimeout(timer);
  }, [memberSearch]);

  // The search runs server-side. `per_page: 500` was clamped to 100 by
  // `handlers/employee.rs`, so filtering client-side searched only the
  // alphabetically-first 100 employee numbers — silently.
  const {
    data: employeesData,
    isLoading: loadingAvailableEmployees,
    isError: availableEmployeesError,
    error: availableEmployeesErrorObj,
    refetch: refetchAvailableEmployees,
  } = useQuery({
    queryKey: ['team-employee-search', selectedTeamId, debouncedMemberSearch],
    queryFn: () => getEmployees({
      search: debouncedMemberSearch || undefined,
      is_active: true,
      per_page: 50,
    }),
    enabled: showAddMemberModal && canManageTeams && canViewEmployees,
  });

  const resetForm = () => {
    setTeamName('');
    setTeamDescription('');
    setTeamTag('general');
    setTeamIsActive(true);
    setEditingTeam(null);
  };

  const createMutation = useMutation({
    mutationFn: (data: CreateTeamRequest) => createTeam(data),
    onSuccess: (created) => {
      queryClient.invalidateQueries({ queryKey: ['teams'] });
      setShowCreateModal(false);
      resetForm();
      setSelectedTeamId(created.id);
      toast.success(t('teams.createSuccess'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: UpdateTeamRequest }) => updateTeam(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['teams'] });
      setShowEditModal(false);
      resetForm();
      toast.success(t('teams.updateSuccess'));
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteTeam(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['teams'] });
      if (selectedTeamId) setSelectedTeamId(null);
      toast.success(t('teams.deleteSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('teams.deleteFailed'))),
  });

  const addMemberMutation = useMutation({
    mutationFn: ({ teamId, employeeId, role }: { teamId: string; employeeId: string; role: string }) =>
      addTeamMember(teamId, { employee_id: employeeId, role }),
    onMutate: ({ employeeId }) =>
      setAddingEmployeeIds((prev) => {
        const next = new Set(prev);
        next.add(employeeId);
        return next;
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['team-members', selectedTeamId] });
      queryClient.invalidateQueries({ queryKey: ['teams'] });
      toast.success(t('teams.memberAdded'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('teams.addMemberFailed'))),
    onSettled: (_data, _err, { employeeId }) =>
      setAddingEmployeeIds((prev) => {
        const next = new Set(prev);
        next.delete(employeeId);
        return next;
      }),
  });

  const removeMemberMutation = useMutation({
    mutationFn: ({ teamId, employeeId }: { teamId: string; employeeId: string }) =>
      removeTeamMember(teamId, employeeId),
    onMutate: ({ employeeId }) => setRemovingEmployeeId(employeeId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['team-members', selectedTeamId] });
      queryClient.invalidateQueries({ queryKey: ['teams'] });
      toast.success(t('teams.memberRemoved'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('teams.removeMemberFailed'))),
    onSettled: () => setRemovingEmployeeId(null),
  });

  const handleSelectTeam = (teamId: string) => {
    setSelectedTeamId(teamId);
    if (!isLargeScreen && typeof window !== 'undefined') {
      window.setTimeout(() => {
        detailRef.current?.scrollIntoView?.({ behavior: 'smooth', block: 'start' });
      }, 40);
    }
  };

  const openCreate = () => {
    resetForm();
    createMutation.reset();
    setShowCreateModal(true);
  };

  const openEdit = (team: TeamWithCount) => {
    setEditingTeam(team);
    setTeamName(team.name);
    setTeamDescription(team.description || '');
    setTeamTag(team.tag);
    setTeamIsActive(team.is_active);
    updateMutation.reset();
    setShowEditModal(true);
  };

  const handleCreate = () => {
    if (!teamName.trim()) return;
    createMutation.mutate({
      name: teamName.trim(),
      description: teamDescription.trim() || undefined,
      tag: teamTag.trim().toLowerCase() || 'general',
    });
  };

  const handleUpdate = () => {
    if (!editingTeam || !teamName.trim()) return;
    updateMutation.mutate({
      id: editingTeam.id,
      data: {
        name: teamName.trim(),
        description: teamDescription.trim(),
        tag: teamTag.trim().toLowerCase() || 'general',
        is_active: teamIsActive,
      },
    });
  };

  const handleDelete = async (team: TeamWithCount) => {
    const ok = await confirmDialog({
      description: t('teams.deleteConfirm', { name: team.name }),
      variant: 'danger',
    });
    if (ok) {
      deleteMutation.mutate(team.id);
    }
  };

  const selectedTeam = teams.find((t) => t.id === selectedTeamId);

  // Unique tags from existing teams for suggestions
  const existingTags = [...new Set(teams.map((t) => t.tag))].sort();

  // Membership is the one thing the server cannot filter on, so it stays here.
  const memberIds = new Set(members.map((m) => m.employee_id));
  const availableEmployees = (employeesData?.data || []).filter((e) => !memberIds.has(e.id));
  const employeeTotal = employeesData?.total ?? 0;
  const searchTruncated = employeeTotal > (employeesData?.data.length ?? 0);

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('teams.title')}
        subtitle={t('teams.subtitle')}
        actions={
          canManageTeams ? (
            <button type="button" onClick={openCreate} className="btn-primary w-full sm:w-auto">
              <Plus className="w-4 h-4" aria-hidden="true" />
              {t('teams.newTeam')}
            </button>
          ) : undefined
        }
      />

      {teamsError ? (
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('teams.loadFailed')}
            description={getErrorMessage(teamsErrorObj, t('teams.loadFailed'))}
            action={
              <button type="button" onClick={() => refetchTeams()} className="btn-primary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      ) : (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          {/* Teams List */}
          {(isLargeScreen || !selectedTeam) && (
          <div className="lg:col-span-1">
            <div className="card !p-0 overflow-hidden">
              <div className="px-5 py-4 border-b border-gray-100 dark:border-slate-800">
                <h2 className="text-sm font-semibold text-gray-900 dark:text-slate-100 tabular-nums">
                  {t('teams.allTeams', { count: teams.length })}
                </h2>
              </div>
              {isLoading ? (
                <div
                  role="status"
                  aria-busy="true"
                  aria-label={t('common.loading')}
                  className="p-4 space-y-3"
                >
                  {[0, 1, 2, 3].map((i) => (
                    <div key={i} className="flex items-center gap-3">
                      <Skeleton className="h-9 w-9 rounded-xl shrink-0" />
                      <div className="flex-1 space-y-1.5">
                        <Skeleton className="h-4 w-2/3" />
                        <Skeleton className="h-3 w-1/2" />
                      </div>
                    </div>
                  ))}
                </div>
              ) : teams.length === 0 ? (
                <div className="p-4">
                  <EmptyState compact icon={Users} title={t('teams.empty')} />
                </div>
              ) : (
                <div className="divide-y divide-gray-100 dark:divide-slate-800">
                  {teams.map((team) => {
                    const tagStyle = getTagStyle(team.tag);
                    const isSelected = selectedTeamId === team.id;
                    return (
                      <button
                        type="button"
                        key={team.id}
                        aria-current={isSelected ? 'true' : undefined}
                        onClick={() => handleSelectTeam(team.id)}
                        className={`min-h-11 w-full text-left flex items-center justify-between gap-2 px-5 py-3.5 transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ring)] ${
                          isSelected
                            ? 'bg-gray-100 dark:bg-slate-800'
                            : 'hover:bg-gray-50 dark:hover:bg-slate-800/60'
                        }`}
                      >
                        <div className="flex items-center gap-3 min-w-0">
                          <div className={`w-9 h-9 rounded-xl flex items-center justify-center text-white shrink-0 ${
                            team.is_active ? tagStyle.icon : 'bg-gray-300 dark:bg-slate-700'
                          }`}>
                            <Users className="w-4 h-4" aria-hidden="true" />
                          </div>
                          <div className="min-w-0">
                            <p className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">{team.name}</p>
                            <p className="text-xs text-gray-500 dark:text-slate-400 truncate tabular-nums">
                              {t('teams.memberCount', { count: team.member_count || 0 })}
                              <span className={`ml-1.5 ${tagStyle.text}`}>
                                {team.tag}
                              </span>
                              {!team.is_active && <span className="ml-1 text-amber-600 dark:text-amber-400">{t('teams.inactiveParen')}</span>}
                            </p>
                          </div>
                        </div>
                        <ChevronRight className={`w-4 h-4 shrink-0 ${isSelected ? 'text-gray-900 dark:text-slate-100' : 'text-gray-400 dark:text-slate-500'}`} aria-hidden="true" />
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
          )}

          {/* Team Detail & Members */}
          {(isLargeScreen || Boolean(selectedTeam)) && (
          <div ref={detailRef} className="lg:col-span-2">
            {selectedTeam ? (
              <div className="space-y-4">
                {!isLargeScreen && (
                  <button
                    type="button"
                    onClick={() => setSelectedTeamId(null)}
                    className="btn-secondary min-h-11 w-full justify-start"
                  >
                    <ArrowLeft className="w-4 h-4 shrink-0" aria-hidden="true" />
                    <span className="truncate">{t('teams.allTeams', { count: teams.length })}</span>
                  </button>
                )}
                {/* Team Info */}
                <div className="card">
                  <div className="flex flex-col sm:flex-row sm:items-start sm:justify-between gap-4">
                    <div className="min-w-0">
                      <h2 className="text-lg font-semibold text-gray-900 dark:text-slate-100 break-words">{selectedTeam.name}</h2>
                      {selectedTeam.description && (
                        <p className="text-sm text-gray-500 dark:text-slate-400 mt-1 break-words">{selectedTeam.description}</p>
                      )}
                      <div className="flex flex-wrap items-center gap-2.5 mt-2.5">
                        {(() => {
                          const tagStyle = getTagStyle(selectedTeam.tag);
                          return (
                            <span className={`text-xs px-2 py-0.5 rounded-full font-medium inline-flex items-center gap-1 ${tagStyle.bg} ${tagStyle.text}`}>
                              <Tag className="w-3 h-3" aria-hidden="true" />
                              {selectedTeam.tag}
                            </span>
                          );
                        })()}
                        <span className={`text-xs px-2 py-0.5 rounded-full font-medium ${
                          selectedTeam.is_active
                            ? 'bg-green-100 text-green-700 dark:bg-emerald-500/15 dark:text-emerald-300'
                            : 'bg-gray-100 text-gray-600 dark:bg-slate-800 dark:text-slate-400'
                        }`}>
                          {selectedTeam.is_active ? t('common.active') : t('common.inactive')}
                        </span>
                        <span className="text-xs text-gray-500 dark:text-slate-400 tabular-nums">
                          {t('teams.memberCount', { count: selectedTeam.member_count || 0 })}
                        </span>
                      </div>
                    </div>
                    {canManageTeams && (
                      <div className="flex flex-wrap items-center gap-2 shrink-0">
                        <button
                          type="button"
                          onClick={() => openEdit(selectedTeam)}
                          className="btn-secondary min-h-11 sm:!min-h-9 !py-2 !px-3.5 text-sm"
                        >
                          {t('common.edit')}
                        </button>
                        <button
                          type="button"
                          onClick={() => handleDelete(selectedTeam)}
                          disabled={deleteMutation.isPending}
                          className="min-h-11 sm:min-h-9 inline-flex items-center justify-center gap-1.5 rounded-xl px-3.5 py-2 text-sm font-medium border border-red-200 dark:border-red-500/30 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {deleteMutation.isPending && (
                            <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                          )}
                          {deleteMutation.isPending ? t('common.deleting') : t('common.delete')}
                        </button>
                      </div>
                    )}
                  </div>
                </div>

                {/* Members */}
                <div className="card !p-0 overflow-hidden">
                  <div className="px-5 sm:px-6 py-4 border-b border-gray-100 dark:border-slate-800 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                    <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100">{t('teams.members')}</h3>
                    {canManageTeams && (
                      <button
                        type="button"
                        onClick={() => { setMemberSearch(''); setShowAddMemberModal(true); }}
                        className="btn-primary min-h-11 sm:!min-h-9 !py-2 !px-3.5 text-sm w-full sm:w-auto"
                      >
                        <UserPlus className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('teams.addMember')}
                      </button>
                    )}
                  </div>
                  {loadingMembers ? (
                    <div
                      role="status"
                      aria-busy="true"
                      aria-label={t('common.loading')}
                      className="p-5 sm:p-6 space-y-3"
                    >
                      {[0, 1, 2].map((i) => (
                        <div key={i} className="flex items-center justify-between gap-3">
                          <div className="flex items-center gap-3 flex-1">
                            <Skeleton className="h-8 w-8 rounded-full shrink-0" />
                            <div className="flex-1 space-y-1.5">
                              <Skeleton className="h-4 w-1/3" />
                              <Skeleton className="h-3 w-1/2" />
                            </div>
                          </div>
                          <Skeleton className="h-6 w-16 rounded-full" />
                        </div>
                      ))}
                    </div>
                  ) : membersError ? (
                    <div className="p-6">
                      <EmptyState
                        icon={AlertTriangle}
                        title={t('teams.membersLoadFailed')}
                        description={getErrorMessage(membersErrorObj, t('teams.membersLoadFailed'))}
                        action={
                          <button type="button" onClick={() => refetchMembers()} className="btn-primary">
                            {t('common.retry')}
                          </button>
                        }
                      />
                    </div>
                  ) : members.length === 0 ? (
                    <div className="p-6">
                      <EmptyState compact icon={Users} title={t('teams.noMembers')} />
                    </div>
                  ) : (
                    <div className="divide-y divide-gray-100 dark:divide-slate-800">
                      {members.map((member) => (
                        <MemberRow
                          key={member.id}
                          member={member}
                          canManage={canManageTeams}
                          onRemove={async () => {
                            const ok = await confirmDialog({
                              description: t('teams.removeMemberConfirm', {
                                name: member.employee_name || t('common.unknown'),
                              }),
                              confirmLabel: t('common.remove'),
                              variant: 'danger',
                            });
                            if (ok) {
                              removeMemberMutation.mutate({
                                teamId: selectedTeamId!,
                                employeeId: member.employee_id,
                              });
                            }
                          }}
                          isRemoving={removingEmployeeId === member.employee_id && removeMemberMutation.isPending}
                        />
                      ))}
                    </div>
                  )}
                </div>
              </div>
            ) : (
              <div className="card">
                <EmptyState compact icon={Users} title={t('teams.selectTeam')} />
              </div>
            )}
          </div>
          )}
        </div>
      )}

      {/* Create Team Modal */}
      <Modal
        open={showCreateModal}
        onClose={() => {
          if (!createMutation.isPending) {
            setShowCreateModal(false);
          }
        }}
        title={t('teams.createTitle')}
        footer={
          <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
            <button
              type="button"
              onClick={() => setShowCreateModal(false)}
              disabled={createMutation.isPending}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button type="submit" form={createFormId} disabled={!teamName.trim() || createMutation.isPending} className="btn-primary">
              {createMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {createMutation.isPending ? t('common.creating') : t('teams.createTitle')}
            </button>
          </div>
        }
      >
        <form
          id={createFormId}
          onSubmit={(e) => {
            e.preventDefault();
            handleCreate();
          }}
          className="space-y-4"
        >
          <FormField label={t('teams.teamName')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={teamName}
                onChange={(e) => setTeamName(e.target.value)}
                className="form-input"
                placeholder={t('teams.teamNamePlaceholder')}
                required
              />
            )}
          </FormField>
          <FormField label={t('common.description')}>
            {(aria) => (
              <textarea
                {...aria}
                value={teamDescription}
                onChange={(e) => setTeamDescription(e.target.value)}
                className="form-input"
                rows={3}
                placeholder={t('teams.descriptionPlaceholder')}
              />
            )}
          </FormField>
          <div>
            <FormField label={t('teams.tag')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={teamTag}
                  onChange={(e) => setTeamTag(e.target.value)}
                  className="form-input"
                  placeholder={t('teams.tagPlaceholder')}
                />
              )}
            </FormField>
            {existingTags.length > 0 && (
              <div className="flex gap-1.5 mt-2 overflow-x-auto pb-1 sm:flex-wrap sm:overflow-visible sm:pb-0 scrollbar-thin">
                {existingTags.map((tag) => {
                  const style = getTagStyle(tag);
                  return (
                    <button
                      key={tag}
                      type="button"
                      aria-pressed={teamTag === tag}
                      onClick={() => setTeamTag(tag)}
                      className={`shrink-0 min-h-11 sm:min-h-0 text-xs px-3 py-1.5 sm:py-1 rounded-full font-medium transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                        teamTag === tag ? `${style.bg} ${style.text} ring-2 ring-offset-1 dark:ring-offset-slate-900 ring-gray-400 dark:ring-slate-500` : `${style.bg} ${style.text} opacity-75 hover:opacity-100`
                      }`}
                    >
                      {tag}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
          {createMutation.isError && (
            <p role="alert" className="text-sm text-red-600 dark:text-red-400">
              {getErrorMessage(createMutation.error, t('teams.createFailed'))}
            </p>
          )}
        </form>
      </Modal>

      <EditTeamModal
        open={showEditModal}
        editFormId={editFormId}
        teamName={teamName}
        setTeamName={setTeamName}
        teamDescription={teamDescription}
        setTeamDescription={setTeamDescription}
        teamTag={teamTag}
        setTeamTag={setTeamTag}
        teamIsActive={teamIsActive}
        setTeamIsActive={setTeamIsActive}
        existingTags={existingTags}
        isSaving={updateMutation.isPending}
        error={updateMutation.isError ? getErrorMessage(updateMutation.error, t('teams.updateFailed')) : ''}
        onSubmit={handleUpdate}
        onClose={() => setShowEditModal(false)}
      />

      <AddTeamMemberModal
        open={showAddMemberModal}
        teamName={selectedTeam?.name || ''}
        memberSearch={memberSearch}
        setMemberSearch={setMemberSearch}
        searchTruncated={searchTruncated}
        shownCount={employeesData?.data.length}
        employeeTotal={employeeTotal}
        canViewEmployees={canViewEmployees}
        loadingAvailableEmployees={loadingAvailableEmployees}
        availableEmployeesError={availableEmployeesError}
        availableEmployeesErrorMessage={availableEmployeesError ? getErrorMessage(availableEmployeesErrorObj, t('employees.searchFailed')) : ''}
        availableEmployees={availableEmployees}
        addingEmployeeIds={addingEmployeeIds}
        onRefetch={() => refetchAvailableEmployees()}
        onAddMember={(employeeId, role) => {
          addMemberMutation.mutate({ teamId: selectedTeamId!, employeeId, role });
        }}
        onClose={() => setShowAddMemberModal(false)}
      />
    </div>
  );
}
