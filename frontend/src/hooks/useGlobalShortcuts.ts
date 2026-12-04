import { useEffect, useRef } from 'react';
import { useNavigate } from 'react-router';
import { useAuth } from '@/context/AuthContext';
import { userCan } from '@/hooks/usePermissions';
import { canUseAdminConsole, hasAnyRole } from '@/lib/roles';
import { ROUTES } from '@/lib/routes';
import { isEditableTarget, openShortcutsModal, toggleSidebarCollapsed } from '@/lib/shortcuts';

export function useGlobalShortcuts(enabled = true): void {
  const { user } = useAuth();
  const navigate = useNavigate();
  const chordRef = useRef<number | null>(null);

  useEffect(() => {
    if (!enabled) return;

    const clearChord = () => {
      if (chordRef.current !== null) {
        window.clearTimeout(chordRef.current);
        chordRef.current = null;
      }
    };

    const hasAdminConsole = canUseAdminConsole(user);
    const hasCompany = Boolean(user?.company_id);

    const resolveGoTarget = (key: string): string | null => {
      if (!user) return null;
      if (hasAdminConsole) {
        switch (key) {
          case 'd':
            return hasCompany && userCan(user, 'view_employees') && !hasAnyRole(user, ['super_admin'])
              ? ROUTES.DASHBOARD
              : null;
          case 'e':
            return hasCompany && userCan(user, 'view_employees') && !hasAnyRole(user, ['super_admin'])
              ? ROUTES.EMPLOYEES
              : null;
          case 'p':
            return hasCompany && userCan(user, 'view_payroll') ? ROUTES.PAYROLL : null;
          case 'a':
            return hasCompany && userCan(user, 'view_attendance') && !hasAnyRole(user, ['super_admin'])
              ? ROUTES.ATTENDANCE
              : null;
          case 'v':
            return hasCompany && userCan(user, 'view_approvals') && !hasAnyRole(user, ['super_admin'])
              ? ROUTES.APPROVALS
              : null;
          case 'r':
            return hasCompany && userCan(user, 'view_reports') ? ROUTES.REPORTS : null;
          case 's':
            return hasCompany && userCan(user, 'manage_company_settings') && !hasAnyRole(user, ['super_admin'])
              ? ROUTES.SETTINGS
              : null;
          default:
            return null;
        }
      }
      switch (key) {
        case 'e':
          return ROUTES.PORTAL_PROFILE;
        case 'p':
          return ROUTES.PORTAL_PAYSLIPS;
        case 'a':
          return ROUTES.PORTAL_ATTENDANCE;
        default:
          return null;
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (isEditableTarget(e.target)) return;
      if (document.querySelector('[role="dialog"]')) return;

      const lower = e.key.toLowerCase();

      if (chordRef.current !== null) {
        clearChord();
        const target = resolveGoTarget(lower);
        if (target) {
          e.preventDefault();
          navigate(target);
        }
        return;
      }

      if (e.key === '?') {
        e.preventDefault();
        openShortcutsModal();
        return;
      }

      if (e.key === '/' && !e.shiftKey) {
        const searchEl =
          document.querySelector<HTMLInputElement>('input[data-search-input]') ??
          document.querySelector<HTMLInputElement>('main input[type="search"], main input[type="text"][placeholder]');
        if (searchEl) {
          e.preventDefault();
          searchEl.focus();
          searchEl.select?.();
        }
        return;
      }

      if (e.key === '[' && !e.shiftKey && hasAdminConsole) {
        e.preventDefault();
        toggleSidebarCollapsed();
        return;
      }

      if (lower === 'g' && !e.shiftKey) {
        chordRef.current = window.setTimeout(() => {
          chordRef.current = null;
        }, 800);
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => {
      clearChord();
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [enabled, navigate, user]);
}
