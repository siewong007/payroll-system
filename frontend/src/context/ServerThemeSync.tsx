import { useCallback, useEffect, useMemo } from 'react';
import { useLocation } from 'react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { getCompanyTheme, updateCompanyTheme } from '@/api/company';
import { consumePrimedPublicTheme, getPublicTheme } from '@/api/platform';
import { useAuth } from '@/context/AuthContext';
import { useAppearance } from '@/context/ThemeContext';
import {
  isCompanyFestiveThemeMode,
  isFestiveThemeMode,
  type CompanyFestiveThemeMode,
  type FestiveThemeMode,
} from '@/lib/festiveThemes';
import { ADMIN_DATA_ROLES, hasAnyRole } from '@/lib/roles';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { ThemeConfigResponse } from '@/types';

function resolveThemeFields(data: ThemeConfigResponse): {
  configured: CompanyFestiveThemeMode;
  motion: boolean;
  effective: FestiveThemeMode;
  effectiveMotion: boolean;
} {
  const configured: CompanyFestiveThemeMode = isCompanyFestiveThemeMode(data.festive_theme)
    ? data.festive_theme
    : 'none';
  const effective: FestiveThemeMode = isFestiveThemeMode(data.effective_festive_theme)
    ? data.effective_festive_theme
    : configured === 'inherit'
      ? 'none'
      : configured;
  const motion = Boolean(data.festive_motion_enabled);
  const effectiveMotion = Boolean(
    data.effective_festive_motion_enabled ?? data.festive_motion_enabled ?? true,
  );
  return { configured, motion, effective, effectiveMotion };
}

/**
 * Synchronizes the server-configured seasonal theme with `ThemeProvider`:
 * - Authenticated users with an active company read `GET /api/company/theme`
 *   (falling back to `GET /api/public/theme` while loading/companyless or when `inherit`).
 * - Unauthenticated / companyless views read the platform default from `GET /api/public/theme`.
 * - Only `super_admin` and company `admin` hold write capability (`canManageFestiveTheme`),
 *   which persists changes to `PUT /api/company/theme` for the active company.
 * - Kiosk display routes (`/kiosk*`) sync from public fallback on boot and the kiosk QR heartbeat.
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
    refetchOnWindowFocus: true,
    retry: false,
  });

  const publicThemeQuery = useQuery({
    queryKey: ['public-theme'],
    queryFn: () => consumePrimedPublicTheme() ?? getPublicTheme(),
    enabled: !isKioskRoute,
    staleTime: 60_000,
    refetchOnWindowFocus: true,
    retry: false,
  });

  const activeData =
    (companyId ? companyThemeQuery.data : undefined) ?? publicThemeQuery.data;

  useEffect(() => {
    if (isKioskRoute) return;
    if (!activeData) {
      if (!isLoading && !companyThemeQuery.isFetching && !publicThemeQuery.isFetching) {
        syncServerFestiveTheme('none', true, 'none', true);
      }
      return;
    }
    const { configured, motion, effective, effectiveMotion } = resolveThemeFields(activeData);
    syncServerFestiveTheme(configured, motion, effective, effectiveMotion);
  }, [
    activeData,
    companyThemeQuery.isFetching,
    isKioskRoute,
    isLoading,
    publicThemeQuery.isFetching,
    syncServerFestiveTheme,
  ]);

  const updateMutation = useMutation({
    mutationFn: ({ mode, motion }: { mode: CompanyFestiveThemeMode; motion: boolean }) =>
      updateCompanyTheme(
        mode === 'inherit'
          ? { festive_theme: 'inherit' }
          : {
              festive_theme: mode,
              festive_motion_enabled: motion,
            },
      ),
  });

  const mutateThemeAsync = updateMutation.mutateAsync;

  const persistCompanyTheme = useCallback(
    async (mode: CompanyFestiveThemeMode, motion: boolean) => {
      if (!companyId) return;
      const previous = queryClient.getQueryData<ThemeConfigResponse>([
        'company-theme',
        companyId,
      ]);
      try {
        const updated = await mutateThemeAsync({ mode, motion });
        queryClient.setQueryData(['company-theme', companyId], updated);
        const {
          configured,
          motion: respMotion,
          effective,
          effectiveMotion,
        } = resolveThemeFields(updated);
        syncServerFestiveTheme(configured, respMotion, effective, effectiveMotion);
        void queryClient.invalidateQueries({ queryKey: ['company'] });
        toast.success(t('ux.festive.saved'));
      } catch (err: unknown) {
        if (previous) {
          const {
            configured,
            motion: prevMotion,
            effective,
            effectiveMotion,
          } = resolveThemeFields(previous);
          syncServerFestiveTheme(configured, prevMotion, effective, effectiveMotion);
        } else {
          syncServerFestiveTheme('none', true, 'none', true);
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
