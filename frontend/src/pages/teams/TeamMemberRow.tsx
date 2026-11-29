import { useTranslation } from 'react-i18next';
import { Loader2, Trash2 } from 'lucide-react';
import type { TeamMember } from '@/types';

export function MemberRow({
  member,
  canManage,
  onRemove,
  isRemoving,
}: {
  member: TeamMember;
  canManage: boolean;
  onRemove: () => void;
  isRemoving: boolean;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center justify-between gap-3 px-5 sm:px-6 py-3">
      <div className="flex items-center gap-3 min-w-0">
        <div className="w-8 h-8 rounded-full bg-gray-100 dark:bg-slate-800 flex items-center justify-center text-xs font-bold text-gray-600 dark:text-slate-300 shrink-0">
          {(member.employee_name || '?')[0]}
        </div>
        <div className="min-w-0">
          <p className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">{member.employee_name || t('common.unknown')}</p>
          <p className="text-xs text-gray-500 dark:text-slate-400 truncate">
            {member.employee_number}
            {member.department ? ` \u2022 ${member.department}` : ''}
            {member.designation ? ` \u2022 ${member.designation}` : ''}
          </p>
        </div>
      </div>
      <div className="flex items-center gap-2 shrink-0">
        <span className={`text-xs px-2 py-0.5 rounded-full font-medium ${
          member.role === 'lead'
            ? 'bg-amber-100 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300'
            : 'bg-gray-100 text-gray-600 dark:bg-slate-800 dark:text-slate-300'
        }`}>
          {t(`teams.roles.${member.role}`, { defaultValue: member.role })}
        </span>
        {canManage && (
          <button
            type="button"
            onClick={onRemove}
            disabled={isRemoving}
            className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 flex items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
            aria-label={t('teams.removeMember')}
            title={t('teams.removeMember')}
          >
            {isRemoving ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Trash2 className="w-4 h-4" aria-hidden="true" />
            )}
          </button>
        )}
      </div>
    </div>
  );
}
