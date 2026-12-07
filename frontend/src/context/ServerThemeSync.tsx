import { useCallback, useEffect, useMemo } from 'react';
import { useLocation } from 'react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { getCompanyTheme, updateCompanyTheme } from '@/api/company';
import { getPublicTheme } from '@/api/platform';
import { useAuth } from '@/context/AuthContext';
import { useAppearance } from '@/context/ThemeContext';
import { isFestiveThemeMode, type FestiveThemeMode } from '@/lib/festiveThemes';
import { ADMIN_DATA_ROLES, hasAnyRole } from '@/lib/roles';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { ThemeConfigResponse } from '@/types';

/**
 * Synchronizes the server-configured seasonal theme with `ThemeProvider`:
 * - Authenticated users with an active company read `GET /api/company/theme`.
 * - Unauthenticated / companyless views read the platform default from `GET /api/public/theme`.
 * - Only `super_admin` and company `admin` hold write capability (`canManageFestiveTheme`),
 *   which persists changes to `PUT /api/company/theme` for the active company.
 * - Kiosk display routes (`/kiosk*`) sync from the kiosk QR heartbeat instead.
 */
export function ServerThemeSync() {
  const { user, isAuthenticated, isLoading } = useAuth();
  const { pathname } = useLocation();
  const { syncServerFestiveTheme, setFestiveController } = useAppearance();
  const queryClient = useQueryClient();
  const toast = useToast();
  const { t } = useTranslation();

  const isKioskRoute = pathname === '/kiosk' || pathname.startsWith('/kiosk/');
  const companyId = isAuthenticated ? user?.company_id ?? null : null;
  const canManage = Boolean(
    !isKioskRoute &&
      isAuthenticated &&
      companyId &&
      hasAnyRole(user, ADMIN_DATA_ROLES),
  );

  const companyThemeQuery = useQuery({
    queryKey: ['company-theme', companyId],
    queryFn: getCompanyTheme,
    enabled: !isKioskRoute && Boolean(companyId),
    staleTime: 60_000,
    retry: false,
  });

  const publicThemeQuery = useQuery({
    queryKey: ['public-theme'],
    queryFn: getPublicTheme,
    enabled: !isKioskRoute && !isLoading && !companyId,
    staleTime: 60_000,
    retry: false,
  });

  const activeData = companyId ? companyThemeQuery.data : publicThemeQuery.data;

  useEffect(() => {
    if (isKioskRoute || isLoading) return;
    if (!activeData) {
      syncServerFestiveTheme('none', true);
      return;
    }
    const mode: FestiveThemeMode = isFestiveThemeMode(activeData.festive_theme)
      ? activeData.festive_theme
      : 'none';
    syncServerFestiveTheme(mode, Boolean(activeData.festive_motion_enabled));
  }, [activeData, isKioskRoute, isLoading, syncServerFestiveTheme]);

  const updateMutation = useMutation({
    mutationFn: ({ mode, motion }: { mode: FestiveThemeMode; motion: boolean }) =>
      updateCompanyTheme({
        festive_theme: mode,
        festive_motion_enabled: motion,
      }),
  });

  const mutateThemeAsync = updateMutation.mutateAsync;

  const persistCompanyTheme = useCallback(
    async (mode: FestiveThemeMode, motion: boolean) => {
      if (!companyId) return;
      const previous = queryClient.getQueryData<ThemeConfigResponse>([
        'company-theme',
        companyId,
      ]);
      try {
        const updated = await mutateThemeAsync({ mode, motion });
        queryClient.setQueryData(['company-theme', companyId], updated);
        const resolved: FestiveThemeMode = isFestiveThemeMode(updated.festive_theme)
          ? updated.festive_theme
          : 'none';
        syncServerFestiveTheme(resolved, Boolean(updated.festive_motion_enabled));
        void queryClient.invalidateQueries({ queryKey: ['company'] });
        toast.success(t('ux.festive.saved'));
      } catch (err: unknown) {
        if (previous) {
          const fallbackMode: FestiveThemeMode = isFestiveThemeMode(previous.festive_theme)
            ? previous.festive_theme
            : 'none';
          syncServerFestiveTheme(fallbackMode, Boolean(previous.festive_motion_enabled));
        } else {
          syncServerFestiveTheme('none', true);
        }
        toast.error(getErrorMessage(err, t('ux.festive.saveFailed')));
      }
    },
    [companyId, mutateThemeAsync, queryClient, syncServerFestiveTheme, t, toast],
  );

  const controller = useMemo(
    () =>
      isKioskRoute
        ? null
        : {
            canManage,
            saving: updateMutation.isPending,
            update: persistCompanyTheme,
          },
    [canManage, isKioskRoute, persistCompanyTheme, updateMutation.isPending],
  );

  useEffect(() => {
    setFestiveController(controller);
    return () => setFestiveController(null);
  }, [controller, setFestiveController]);

  return null;
}
