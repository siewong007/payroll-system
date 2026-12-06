import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation } from '@tanstack/react-query';
import { Loader2 } from 'lucide-react';
import { type PermissionDescriptor, type PermissionKey } from '@/api/permissions';
import { userGroupsApi, type UserGroup } from '@/api/userGroups';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { useAuth } from '@/context/AuthContext';
import { getErrorMessage } from '@/lib/utils';
import type { StepUpCredentials } from '@/types';

const PAYROLL_PREPARE_PERMISSIONS = new Set<PermissionKey>([
  'manage_payroll_draft',
  'submit_payroll',
  'manage_employees',
  'import_employees',
]);
const PAYROLL_APPROVE_PERMISSIONS = new Set<PermissionKey>([
  'approve_payroll',
  'mark_payroll_paid',
]);

export function GroupEditor({
  group,
  permissionsByGroup,
  onClose,
  onSaved,
}: {
  group: UserGroup | null;
  permissionsByGroup: Map<string, PermissionDescriptor[]>;
  onClose: () => void;
  onSaved: (wasEditing: boolean) => void;
}) {
  const { t } = useTranslation();
  const { user: currentUser } = useAuth();
  const actorTwoFactorEnabled = Boolean(currentUser?.two_factor_enabled);
  const [name, setName] = useState(group?.name ?? '');
  const [description, setDescription] = useState(group?.description ?? '');
  const [isActive, setIsActive] = useState(group?.is_active ?? true);
  const [selected, setSelected] = useState<PermissionKey[]>(group?.permissions ?? []);
  const [actorPassword, setActorPassword] = useState('');
  const [actorTotpCode, setActorTotpCode] = useState('');
  const [error, setError] = useState<string | null>(null);

  const hasPreparePermission = selected.some((k) => PAYROLL_PREPARE_PERMISSIONS.has(k));
  const hasApprovePermission = selected.some((k) => PAYROLL_APPROVE_PERMISSIONS.has(k));

  const isPermissionDisabled = (key: PermissionKey) =>
    (PAYROLL_APPROVE_PERMISSIONS.has(key) && hasPreparePermission && !selected.includes(key)) ||
    (PAYROLL_PREPARE_PERMISSIONS.has(key) && hasApprovePermission && !selected.includes(key));

  const save = useMutation({
    mutationFn: async () => {
      const trimmedName = name.trim();
      const trimmedDesc = description.trim();
      const stepUp: StepUpCredentials = {
        actor_password: actorPassword,
        ...(actorTwoFactorEnabled && actorTotpCode.trim()
          ? { actor_totp_code: actorTotpCode.trim() }
          : {}),
      };
      if (group) {
        return userGroupsApi.update(group.id, {
          name: trimmedName,
          description: trimmedDesc,
          is_active: isActive,
          permissions: selected,
          ...stepUp,
        });
      }
      return userGroupsApi.create({
        name: trimmedName,
        description: trimmedDesc || undefined,
        permissions: selected,
        ...stepUp,
      });
    },
    onSuccess: () => onSaved(Boolean(group)),
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('userGroups.saveFailed')));
    },
  });

  function toggle(key: PermissionKey) {
    if (isPermissionDisabled(key)) return;
    setSelected((current) =>
      current.includes(key) ? current.filter((k) => k !== key) : [...current, key],
    );
  }

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setError(t('validation.required'));
      return;
    }
    if (!actorPassword) {
      setError(t('users.errors.actorPasswordRequired'));
      return;
    }
    if (actorTwoFactorEnabled && !actorTotpCode.trim()) {
      setError(t('users.errors.actorTotpRequired'));
      return;
    }
    setError(null);
    save.mutate();
  };

  const selectGroup = (groupPermissions: PermissionDescriptor[]) => {
    setSelected((current) => {
      const next = [...current];
      for (const p of groupPermissions) {
        if (next.includes(p.key)) continue;
        const hasPrep = next.some((k) => PAYROLL_PREPARE_PERMISSIONS.has(k));
        const hasAppr = next.includes('approve_payroll');
        if (p.key === 'approve_payroll' && hasPrep) continue;
        if (PAYROLL_PREPARE_PERMISSIONS.has(p.key) && hasAppr) continue;
        next.push(p.key);
      }
      return next;
    });
  };

  const clearGroup = (groupPermissions: PermissionDescriptor[]) => {
    const groupKeys = new Set(groupPermissions.map((p) => p.key));
    setSelected((current) => current.filter((k) => !groupKeys.has(k)));
  };

  return (
    <Modal
      open
      onClose={() => { if (!save.isPending) onClose(); }}
      title={group ? t('userGroups.editGroup') : t('userGroups.newGroup')}
      maxWidth="max-w-2xl"
      footer={
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
          <button type="button" disabled={save.isPending} className="btn-secondary w-full sm:w-auto" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form="group-editor-form"
            className="btn-primary w-full sm:w-auto inline-flex items-center justify-center gap-2"
            disabled={
              !name.trim() ||
              !actorPassword ||
              (actorTwoFactorEnabled && !actorTotpCode.trim()) ||
              save.isPending
            }
          >
            {save.isPending ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                {t('common.saving')}
              </>
            ) : (
              t('common.save')
            )}
          </button>
        </div>
      }
    >
      <form id="group-editor-form" onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div
            role="alert"
            className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/25"
          >
            {error}
          </div>
        )}

        <FormField label={t('common.name')} required>
          {(aria) => (
            <input
              {...aria}
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="form-input"
            />
          )}
        </FormField>

        <FormField label={t('common.description')}>
          {(aria) => (
            <input
              {...aria}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="form-input"
            />
          )}
        </FormField>

        {group && (
          <label className="min-h-11 sm:min-h-9 flex items-center gap-2 text-sm text-gray-700 dark:text-slate-200 cursor-pointer">
            <input
              type="checkbox"
              checked={isActive}
              onChange={(e) => setIsActive(e.target.checked)}
              className="rounded border-gray-300 dark:border-slate-600 text-[var(--accent-1)] focus:ring-[var(--ring)]"
            />
            {t('userGroups.activeLabel')}
          </label>
        )}

        <div className="space-y-3">
          <div className="space-y-1">
            <p className="text-xs font-medium text-gray-600 dark:text-slate-300">{t('userGroups.permissionsGranted')}</p>
            {(hasPreparePermission || hasApprovePermission) && (
              <p className="text-xs text-amber-700 dark:text-amber-400">{t('userGroups.payrollSeparationHint')}</p>
            )}
          </div>
          {[...permissionsByGroup.entries()].map(([groupName, permissions]) => {
            const localizedGroup = t(`permissions.groups.${groupName.toLowerCase().replace(/[^a-z0-9]+/g, '_')}`, { defaultValue: groupName });
            const hasAnySelected = permissions.some((p) => selected.includes(p.key));
            return (
              <fieldset key={groupName} className="rounded-xl border border-gray-200 dark:border-slate-700/80 p-3.5 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <legend className="text-[11px] uppercase tracking-wider font-semibold text-gray-600 dark:text-slate-300">
                    {localizedGroup}
                  </legend>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => selectGroup(permissions)}
                      aria-label={`${t('common.selectAll')} — ${localizedGroup}`}
                      className="min-h-11 sm:min-h-8 px-2.5 sm:px-2 py-1 text-xs font-medium text-[var(--accent-1)] hover:bg-[var(--accent-soft)] rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors"
                    >
                      {t('common.selectAll')}
                    </button>
                    {hasAnySelected && (
                      <button
                        type="button"
                        onClick={() => clearGroup(permissions)}
                        aria-label={`${t('common.clear')} — ${localizedGroup}`}
                        className="min-h-11 sm:min-h-8 px-2.5 sm:px-2 py-1 text-xs font-medium text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800 rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors"
                      >
                        {t('common.clear')}
                      </button>
                    )}
                  </div>
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                  {permissions.map((permission) => {
                    const disabled = isPermissionDisabled(permission.key);
                    return (
                      <label
                        key={permission.key}
                        className={`flex items-center gap-2 min-h-11 sm:min-h-9 rounded-lg px-2 py-1.5 text-sm text-gray-800 dark:text-slate-200 hover:bg-gray-50 dark:hover:bg-slate-800/60 has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-[var(--ring)] transition-colors ${disabled ? 'opacity-50 cursor-not-allowed' : 'cursor-pointer'}`}
                      >
                        <input
                          type="checkbox"
                          checked={selected.includes(permission.key)}
                          disabled={disabled}
                          onChange={() => toggle(permission.key)}
                          className="rounded border-gray-300 dark:border-slate-600 text-[var(--accent-1)] focus:ring-[var(--ring)]"
                        />
                        {t(`permissions.labels.${permission.key}`, { defaultValue: permission.label })}
                      </label>
                    );
                  })}
                </div>
              </fieldset>
            );
          })}
        </div>

        <div className="space-y-4 pt-3 border-t border-gray-200 dark:border-slate-700">
          <FormField label={t('users.confirmWithYourPassword')} required>
            {(aria) => (
              <input
                {...aria}
                type="password"
                value={actorPassword}
                onChange={(e) => setActorPassword(e.target.value)}
                placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                className="form-input"
                autoComplete="current-password"
                required
              />
            )}
          </FormField>
          {actorTwoFactorEnabled && (
            <FormField label={t('auth.twoFactor.title')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  inputMode="text"
                  autoComplete="one-time-code"
                  value={actorTotpCode}
                  onChange={(e) => setActorTotpCode(e.target.value)}
                  placeholder="123456"
                  className="form-input text-center tracking-widest"
                  required
                />
              )}
            </FormField>
          )}
        </div>
      </form>
    </Modal>
  );
}
