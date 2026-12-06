import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Loader2, Plus, Trash2, Users } from 'lucide-react';
import { permissionsApi, type PermissionDescriptor, type PermissionKey } from '@/api/permissions';
import { userGroupsApi, type UserGroup } from '@/api/userGroups';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { StepUpConfirmModal } from '@/components/ui/StepUpConfirmModal';
import { useAuth } from '@/context/AuthContext';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { StepUpCredentials } from '@/types';
import { GroupEditor } from './GroupEditor';
import { GroupMembersModal } from './GroupMembersModal';

/**
 * User groups grant permissions on top of roles.
 *
 * Roles stay code-defined because payroll separation of duties depends on being
 * reviewable in one place; groups cover what roles cannot express — "the two
 * people who also handle the calendar", "contractors who may read attendance
 * and nothing else". Grants are additive only: a group can never remove a
 * capability a role confers, so the answer to "why can this person do X?" is
 * always a union and never an ordering.
 */
const NON_DELEGABLE_PERMISSIONS = new Set<PermissionKey>([
  'manage_company_groups',
  'manage_users',
  'manage_companies',
  'manage_backups',
  'manage_platform_settings',
]);

export function UserGroups() {
  const { t } = useTranslation();
  const toast = useToast();
  const { user } = useAuth();
  const { can } = usePermissions();
  const canManageGroups = can('manage_company_groups');
  const userRoles = user?.roles;
  const userPermissions = user?.permissions;
  const isSuperAdmin = Boolean(userRoles?.includes('super_admin'));
  const canEditGroup = (group: UserGroup) =>
    canManageGroups && (isSuperAdmin || group.permissions.every((p) => can(p)));
  const queryClient = useQueryClient();
  const [editing, setEditing] = useState<UserGroup | null>(null);
  const [creating, setCreating] = useState(false);
  const [membersGroup, setMembersGroup] = useState<UserGroup | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<UserGroup | null>(null);
  const [deleteStepUpError, setDeleteStepUpError] = useState('');
  const [deletingGroupId, setDeletingGroupId] = useState<string | null>(null);

  const groups = useQuery({ queryKey: ['user-groups'], queryFn: userGroupsApi.list });
  const matrix = useQuery({
    queryKey: ['auth', 'permissions', 'matrix'],
    queryFn: permissionsApi.matrix,
    staleTime: 5 * 60_000,
  });

  const remove = useMutation({
    mutationFn: ({ groupId, stepUp }: { groupId: string; stepUp: StepUpCredentials }) =>
      userGroupsApi.remove(groupId, stepUp),
    onMutate: ({ groupId }) => setDeletingGroupId(groupId),
    onSettled: () => setDeletingGroupId(null),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['user-groups'] });
      toast.success(t('userGroups.deleteSuccess'));
      setDeleteTarget(null);
      setDeleteStepUpError('');
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('userGroups.deleteFailed'));
      setDeleteStepUpError(msg);
      toast.error(msg);
    },
  });

  const permissionsByGroup = useMemo(() => {
    const grouped = new Map<string, PermissionDescriptor[]>();
    const allowAll = Boolean(userRoles?.includes('super_admin'));
    for (const permission of matrix.data?.permissions ?? []) {
      if (NON_DELEGABLE_PERMISSIONS.has(permission.key)) continue;
      if (!allowAll && !(userPermissions?.includes(permission.key) ?? false)) continue;
      const list = grouped.get(permission.group) ?? [];
      list.push(permission);
      grouped.set(permission.group, list);
    }
    return grouped;
  }, [matrix.data, userRoles, userPermissions]);

  const labelFor = useMemo(() => {
    const labels = new Map<string, string>();
    for (const permission of matrix.data?.permissions ?? []) {
      labels.set(permission.key, t(`permissions.labels.${permission.key}`, { defaultValue: permission.label }));
    }
    return labels;
  }, [matrix.data, t]);

  if (groups.isLoading || matrix.isLoading) {
    return (
      <div className="space-y-6">
        <PageHeader title={t('userGroups.title')} subtitle={t('userGroups.subtitle')} />
        <div role="status" aria-label={t('common.loading')} className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          {[0, 1].map((i) => (
            <div key={i} className="card p-5 space-y-3">
              <Skeleton className="h-5 w-40" />
              <Skeleton className="h-4 w-64" />
              <div className="flex gap-2 pt-1">
                <Skeleton className="h-6 w-24 rounded-full" />
                <Skeleton className="h-6 w-28 rounded-full" />
              </div>
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (groups.isError || matrix.isError) {
    return (
      <div className="space-y-6">
        <PageHeader title={t('userGroups.title')} subtitle={t('userGroups.subtitle')} />
        <div className="card">
          <EmptyState
            icon={AlertTriangle}
            title={t('userGroups.loadFailed')}
            description={getErrorMessage(groups.error ?? matrix.error, t('common.error'))}
            action={
              <button
                type="button"
                onClick={() => {
                  if (groups.isError) void groups.refetch();
                  if (matrix.isError) void matrix.refetch();
                }}
                className="btn-secondary"
              >
                {t('common.retry')}
              </button>
            }
          />
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('userGroups.title')}
        subtitle={t('userGroups.subtitle')}
        actions={
          canManageGroups ? (
            <button type="button" className="btn-primary w-full sm:w-auto" onClick={() => setCreating(true)}>
              <Plus className="w-4 h-4" aria-hidden="true" />
              {t('userGroups.newGroup')}
            </button>
          ) : undefined
        }
      />

      {groups.data?.length === 0 && (
        <div className="card">
          <EmptyState
            icon={Users}
            title={t('userGroups.empty')}
            action={
              canManageGroups ? (
                <button type="button" className="btn-primary" onClick={() => setCreating(true)}>
                  <Plus className="w-4 h-4" aria-hidden="true" />
                  {t('userGroups.newGroup')}
                </button>
              ) : undefined
            }
          />
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        {groups.data?.map((group) => (
          <div key={group.id} className="card p-5 space-y-3">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <h2 className="font-semibold text-gray-900 dark:text-slate-100 truncate">{group.name}</h2>
                {group.description && (
                  <p className="text-sm text-gray-500 dark:text-slate-400 mt-0.5 break-words">{group.description}</p>
                )}
              </div>
              <div className="flex items-center gap-2 shrink-0">
                {!group.is_active && (
                  <span className="text-[11px] uppercase tracking-wider font-semibold text-amber-700 dark:text-amber-400">
                    {t('userGroups.suspended')}
                  </span>
                )}
                {canEditGroup(group) && (
                  <button
                    type="button"
                    className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center p-1.5 text-gray-500 dark:text-slate-400 hover:text-red-700 dark:hover:text-red-400 rounded-lg hover:bg-red-50 dark:hover:bg-red-500/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] disabled:opacity-50 transition-colors"
                    aria-label={t('userGroups.deleteGroup', { name: group.name })}
                    disabled={deletingGroupId === group.id}
                    onClick={() => {
                      setDeleteStepUpError('');
                      setDeleteTarget(group);
                    }}
                  >
                    {deletingGroupId === group.id ? (
                      <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Trash2 className="w-4 h-4" aria-hidden="true" />
                    )}
                  </button>
                )}
              </div>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {group.permissions.length === 0 ? (
                <span className="text-xs text-gray-600 dark:text-slate-400">{t('userGroups.grantsNothing')}</span>
              ) : (
                group.permissions.map((key) => (
                  <span
                    key={key}
                    className="text-xs px-2 py-0.5 rounded-full bg-[var(--accent-soft)] text-[var(--accent-1)] border border-[var(--border)]"
                  >
                    {labelFor.get(key) ?? key}
                  </span>
                ))
              )}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
              <span className="text-xs text-gray-600 dark:text-slate-400">
                {t('teams.memberCount', { count: group.member_count })}
              </span>
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  className="btn-secondary text-xs min-h-11 sm:min-h-9"
                  aria-label={t('userGroups.manageMembersFor', { name: group.name })}
                  onClick={() => setMembersGroup(group)}
                >
                  <Users className="w-3.5 h-3.5" aria-hidden="true" />
                  {t('userGroups.members')}
                </button>
                {canEditGroup(group) && (
                  <button
                    type="button"
                    className="btn-secondary text-xs min-h-11 sm:min-h-9"
                    aria-label={t('common.editName', { name: group.name })}
                    onClick={() => setEditing(group)}
                  >
                    {t('common.edit')}
                  </button>
                )}
              </div>
            </div>
          </div>
        ))}
      </div>

      {(creating || editing) && (
        <GroupEditor
          group={editing}
          permissionsByGroup={permissionsByGroup}
          onClose={() => {
            setCreating(false);
            setEditing(null);
          }}
          onSaved={(wasEditing) => {
            queryClient.invalidateQueries({ queryKey: ['user-groups'] });
            toast.success(wasEditing ? t('userGroups.updateSuccess') : t('userGroups.createSuccess'));
            setCreating(false);
            setEditing(null);
          }}
        />
      )}

      {membersGroup && (
        <GroupMembersModal
          group={membersGroup}
          canManageUsers={canEditGroup(membersGroup)}
          onClose={() => setMembersGroup(null)}
        />
      )}

      <StepUpConfirmModal
        open={deleteTarget !== null}
        onClose={() => {
          if (!remove.isPending) {
            setDeleteTarget(null);
            setDeleteStepUpError('');
          }
        }}
        title={deleteTarget ? t('userGroups.deleteGroup', { name: deleteTarget.name }) : ''}
        description={
          deleteTarget ? t('userGroups.deleteConfirm', { name: deleteTarget.name }) : undefined
        }
        confirmLabel={t('common.delete')}
        pendingLabel={t('common.deleting')}
        variant="danger"
        pending={remove.isPending}
        error={deleteStepUpError}
        onConfirm={(stepUp) => {
          if (deleteTarget) {
            setDeleteStepUpError('');
            remove.mutate({ groupId: deleteTarget.id, stepUp });
          }
        }}
      />
    </div>
  );
}
