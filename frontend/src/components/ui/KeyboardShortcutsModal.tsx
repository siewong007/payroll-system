import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Modal } from '@/components/ui/Modal';
import { useAuth } from '@/context/AuthContext';
import { userCan } from '@/hooks/usePermissions';
import { canUseAdminConsole, hasAnyRole } from '@/lib/roles';
import { saveShortcutLabel, searchShortcutLabel, subscribeShortcutsModal } from '@/lib/shortcuts';

interface ShortcutRow {
  keys: string[];
  label: string;
}

export function KeyboardShortcutsModal({ defaultOpen = false }: { defaultOpen?: boolean }) {
  const { t } = useTranslation();
  const { user } = useAuth();
  const [open, setOpen] = useState(defaultOpen);

  useEffect(() => subscribeShortcutsModal(() => setOpen(true)), []);

  const hasAdminConsole = canUseAdminConsole(user);
  const hasCompany = Boolean(user?.company_id);

  const generalRows: ShortcutRow[] = [
    { keys: [searchShortcutLabel()], label: t('ux.shortcuts.openSearch') },
    { keys: ['/'], label: t('ux.shortcuts.focusSearch') },
    ...(hasAdminConsole
      ? [{ keys: ['['], label: t('ux.shortcuts.toggleSidebar') }]
      : []),
    { keys: [saveShortcutLabel()], label: t('ux.shortcuts.saveForm') },
    { keys: ['?'], label: t('ux.shortcuts.showHelp') },
    { keys: ['Esc'], label: t('ux.shortcuts.closeModal') },
  ];

  const navigationRows: ShortcutRow[] = [];
  if (hasAdminConsole) {
    if (hasCompany && userCan(user, 'view_employees') && !hasAnyRole(user, ['super_admin'])) {
      navigationRows.push(
        { keys: ['G', 'D'], label: t('nav.dashboard') },
        { keys: ['G', 'E'], label: t('nav.employees') },
      );
    }
    if (hasCompany && userCan(user, 'view_payroll')) {
      navigationRows.push({ keys: ['G', 'P'], label: t('nav.payroll') });
    }
    if (hasCompany && userCan(user, 'view_attendance') && !hasAnyRole(user, ['super_admin'])) {
      navigationRows.push({ keys: ['G', 'A'], label: t('nav.attendance') });
    }
    if (hasCompany && userCan(user, 'view_approvals') && !hasAnyRole(user, ['super_admin'])) {
      navigationRows.push({ keys: ['G', 'V'], label: t('nav.approvals') });
    }
    if (hasCompany && userCan(user, 'view_reports')) {
      navigationRows.push({ keys: ['G', 'R'], label: t('nav.reports') });
    }
    if (hasCompany && userCan(user, 'manage_company_settings') && !hasAnyRole(user, ['super_admin'])) {
      navigationRows.push({ keys: ['G', 'S'], label: t('nav.settings') });
    }
  } else {
    navigationRows.push(
      { keys: ['G', 'P'], label: t('nav.portal.payslips') },
      { keys: ['G', 'A'], label: t('nav.portal.attendance') },
      { keys: ['G', 'E'], label: t('nav.portal.profile') },
    );
  }

  return (
    <Modal open={open} onClose={() => setOpen(false)} title={t('ux.shortcuts.title')} maxWidth="max-w-lg">
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-6">
        <div>
          <p className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--subtle-foreground)] mb-2.5">
            {t('ux.shortcuts.sectionGeneral')}
          </p>
          <div className="space-y-2">
            {generalRows.map((row) => (
              <div key={row.label} className="flex items-center justify-between gap-3 py-1">
                <span className="text-[13px] text-[var(--foreground)]">{row.label}</span>
                <span className="inline-flex items-center gap-1 shrink-0">
                  {row.keys.map((key) => (
                    <kbd
                      key={key}
                      className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--muted-foreground)]"
                    >
                      {key}
                    </kbd>
                  ))}
                </span>
              </div>
            ))}
          </div>
        </div>

        {navigationRows.length > 0 && (
          <div>
            <p className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--subtle-foreground)] mb-2.5">
              {t('ux.shortcuts.sectionNavigation')}
            </p>
            <div className="space-y-2">
              {navigationRows.map((row) => (
                <div key={row.label} className="flex items-center justify-between gap-3 py-1">
                  <span className="text-[13px] text-[var(--foreground)]">{row.label}</span>
                  <span className="inline-flex items-center gap-1 shrink-0">
                    {row.keys.map((key) => (
                      <kbd
                        key={key}
                        className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--muted-foreground)]"
                      >
                        {key}
                      </kbd>
                    ))}
                  </span>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </Modal>
  );
}
