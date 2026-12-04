import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Loader2, Search, Trash2, UserPlus } from 'lucide-react';
import { listUsers } from '@/api/admin';
import { userGroupsApi, type UserGroup, type UserGroupMember } from '@/api/userGroups';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { StepUpConfirmModal } from '@/components/ui/StepUpConfirmModal';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { StepUpCredentials } from '@/types';

export function GroupMembersModal({
  group,
  canManageUsers,
  onClose,
}: {
  group: UserGroup;
  canManageUsers: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const toast = useToast();
  const [search, setSearch] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [addingUserId, setAddingUserId] = useState<string | null>(null);
  const [removingUserId, setRemovingUserId] = useState<string | null>(null);
  const [pendingAddUser, setPendingAddUser] = useState<{ id: string; full_name: string } | null>(null);
  const [addStepUpError, setAddStepUpError] = useState('');
  const [pendingRemoveMember, setPendingRemoveMember] = useState<UserGroupMember | null>(null);
  const [removeStepUpError, setRemoveStepUpError] = useState('');

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedSearch(search.trim()), 250);
    return () => window.clearTimeout(timer);
  }, [search]);

  const membersQuery = useQuery({
    queryKey: ['user-group-members', group.id],
    queryFn: () => userGroupsApi.members(group.id),
  });

  const usersQuery = useQuery({
    queryKey: ['admin-users', 'group-picker', group.company_id, debouncedSearch],
    queryFn: () => listUsers({ companyId: group.company_id, search: debouncedSearch || undefined, perPage: 50 }),
    enabled: canManageUsers,
  });

  const addMutation = useMutation({
    mutationFn: ({ userId, stepUp }: { userId: string; stepUp: StepUpCredentials }) =>
      userGroupsApi.addMember(group.id, userId, stepUp),
    onMutate: ({ userId }) => setAddingUserId(userId),
    onSettled: () => setAddingUserId(null),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['user-group-members', group.id] });
      queryClient.invalidateQueries({ queryKey: ['user-groups'] });
      toast.success(t('userGroups.memberAdded'));
      setPendingAddUser(null);
      setAddStepUpError('');
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('userGroups.addMemberFailed'));
      setAddStepUpError(msg);
      toast.error(msg);
    },
  });

  const removeMutation = useMutation({
    mutationFn: ({ userId, stepUp }: { userId: string; stepUp: StepUpCredentials }) =>
      userGroupsApi.removeMember(group.id, userId, stepUp),
    onMutate: ({ userId }) => setRemovingUserId(userId),
    onSettled: () => setRemovingUserId(null),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['user-group-members', group.id] });
      queryClient.invalidateQueries({ queryKey: ['user-groups'] });
      toast.success(t('userGroups.memberRemoved'));
      setPendingRemoveMember(null);
      setRemoveStepUpError('');
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('userGroups.removeMemberFailed'));
      setRemoveStepUpError(msg);
      toast.error(msg);
    },
  });

  const members: UserGroupMember[] = useMemo(() => membersQuery.data ?? [], [membersQuery.data]);
  const memberIds = useMemo(() => new Set(members.map((m) => m.user_id)), [members]);

  const candidates = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (usersQuery.data?.data ?? []).filter((u) => {
      if (u.is_active === false || memberIds.has(u.id)) return false;
      if (!q) return true;
      return u.full_name.toLowerCase().includes(q) || u.email.toLowerCase().includes(q);
    });
  }, [usersQuery.data, memberIds, search]);

  const handleRemove = (member: UserGroupMember) => {
    setRemoveStepUpError('');
    setPendingRemoveMember(member);
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('userGroups.membersTitle', { name: group.name })}
      maxWidth="max-w-lg"
      footer={
        <div className="flex justify-end">
          <button type="button" onClick={onClose} className="btn-secondary w-full sm:w-auto">
            {t('common.close')}
          </button>
        </div>
      }
    >
      <div className="space-y-5">
        <div>
          <h3 className="text-xs font-semibold uppercase tracking-wider text-gray-600 dark:text-slate-400 mb-2">
            {t('userGroups.currentMembers', { count: members.length })}
          </h3>
          {membersQuery.isLoading ? (
            <div role="status" aria-label={t('common.loading')} className="space-y-2 py-2">
              <Skeleton className="h-12 w-full rounded-xl" />
              <Skeleton className="h-12 w-full rounded-xl" />
            </div>
          ) : membersQuery.isError ? (
            <EmptyState
              compact
              icon={AlertTriangle}
              title={t('userGroups.membersLoadFailed')}
              description={getErrorMessage(membersQuery.error, t('common.error'))}
              action={
                <button type="button" onClick={() => void membersQuery.refetch()} className="btn-secondary">
                  {t('common.retry')}
                </button>
              }
            />
          ) : members.length === 0 ? (
            <p className="text-sm text-gray-600 dark:text-slate-400 py-2">{t('userGroups.noMembers')}</p>
          ) : (
            <ul className="divide-y divide-gray-100 dark:divide-slate-800 sm:max-h-56 sm:overflow-y-auto border border-gray-100 dark:border-slate-800 rounded-xl">
              {members.map((m) => (
                <li key={m.user_id} className="flex items-center justify-between gap-3 px-3 py-2.5">
                  <div className="min-w-0">
                    <p className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">{m.full_name}</p>
                    <p className="text-xs text-gray-600 dark:text-slate-400 truncate">{m.email}</p>
                  </div>
                  {canManageUsers && (
                    <button
                      type="button"
                      disabled={removingUserId === m.user_id}
                      onClick={() => { void handleRemove(m); }}
                      aria-label={t('userGroups.removeMemberName', { name: m.full_name })}
                      className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center p-1.5 text-gray-500 dark:text-slate-400 hover:text-red-700 dark:hover:text-red-400 rounded-lg hover:bg-red-50 dark:hover:bg-red-500/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] disabled:opacity-50 transition-colors"
                    >
                      {removingUserId === m.user_id ? (
                        <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                      ) : (
                        <Trash2 className="w-4 h-4" aria-hidden="true" />
                      )}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>

        {canManageUsers && (
          <div className="space-y-2.5 pt-2 border-t border-gray-100 dark:border-slate-800">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-gray-600 dark:text-slate-400">
              {t('userGroups.addMember')}
            </h3>
            <div className="relative">
              <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-400 dark:text-slate-500" aria-hidden="true" />
              <input
                type="search"
                aria-label={t('users.searchLabel')}
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="form-input pl-9"
                placeholder={t('users.searchPlaceholder')}
              />
            </div>

            {usersQuery.isLoading ? (
              <div role="status" aria-label={t('common.loading')} className="space-y-2 py-2">
                <Skeleton className="h-11 w-full rounded-xl" />
                <Skeleton className="h-11 w-full rounded-xl" />
              </div>
            ) : usersQuery.isError ? (
              <EmptyState
                compact
                icon={AlertTriangle}
                title={t('users.loadFailed')}
                description={getErrorMessage(usersQuery.error, t('common.error'))}
                action={
                  <button type="button" onClick={() => void usersQuery.refetch()} className="btn-secondary">
                    {t('common.retry')}
                  </button>
                }
              />
            ) : candidates.length === 0 ? (
              <p className="text-sm text-gray-600 dark:text-slate-400 py-2">
                {search.trim() ? t('common.noResults') : t('userGroups.allUsersAdded')}
              </p>
            ) : (
              <ul className="divide-y divide-gray-100 dark:divide-slate-800 sm:max-h-48 sm:overflow-y-auto border border-gray-100 dark:border-slate-800 rounded-xl">
                {candidates.map((u) => (
                  <li key={u.id} className="flex items-center justify-between gap-3 px-3 py-2">
                    <div className="min-w-0">
                      <p className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">{u.full_name}</p>
                      <p className="text-xs text-gray-600 dark:text-slate-400 truncate">{u.email}</p>
                    </div>
                    <button
                      type="button"
                      disabled={addingUserId === u.id}
                      onClick={() => {
                        setAddStepUpError('');
                        setPendingAddUser({ id: u.id, full_name: u.full_name });
                      }}
                      aria-label={t('userGroups.addMemberName', { name: u.full_name })}
                      className="btn-secondary text-xs min-h-11 sm:min-h-9 shrink-0 inline-flex items-center gap-1.5"
                    >
                      {addingUserId === u.id ? (
                        <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                      ) : (
                        <UserPlus className="w-3.5 h-3.5" aria-hidden="true" />
                      )}
                      {addingUserId === u.id ? t('common.adding') : t('common.add')}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>

      <StepUpConfirmModal
        open={pendingAddUser !== null}
        onClose={() => {
          if (!addMutation.isPending) {
            setPendingAddUser(null);
            setAddStepUpError('');
          }
        }}
        title={t('userGroups.confirmAddMemberTitle')}
        description={
          pendingAddUser
            ? t('userGroups.addMemberConfirm', { name: pendingAddUser.full_name })
            : undefined
        }
        confirmLabel={t('common.add')}
        pendingLabel={t('common.adding')}
        pending={addMutation.isPending}
        error={addStepUpError}
        onConfirm={(stepUp) => {
          if (pendingAddUser) {
            setAddStepUpError('');
            addMutation.mutate({ userId: pendingAddUser.id, stepUp });
          }
        }}
      />

      <StepUpConfirmModal
        open={pendingRemoveMember !== null}
        onClose={() => {
          if (!removeMutation.isPending) {
            setPendingRemoveMember(null);
            setRemoveStepUpError('');
          }
        }}
        title={t('userGroups.removeMember')}
        description={
          pendingRemoveMember
            ? t('userGroups.removeMemberConfirm', { name: pendingRemoveMember.full_name })
            : undefined
        }
        confirmLabel={t('common.remove')}
        pendingLabel={t('common.remove')}
        pending={removeMutation.isPending}
        error={removeStepUpError}
        onConfirm={(stepUp) => {
          if (pendingRemoveMember) {
            setRemoveStepUpError('');
            removeMutation.mutate({ userId: pendingRemoveMember.user_id, stepUp });
          }
        }}
      />
    </Modal>
  );
}
