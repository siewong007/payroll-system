import { Suspense, lazy, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  Banknote,
  Bell,
  Calculator,
  CalendarCog,
  Landmark,
  Layers,
  ListChecks,
  Mail,
  MonitorSmartphone,
  ShieldCheck,
  SlidersHorizontal,
  Smartphone,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { getSettings, bulkUpdateSettings } from '@/api/settings';
import type { CompanySetting, SettingUpdate } from '@/types';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { useUnsavedChanges } from '@/hooks/useUnsavedChanges';
import { usePermissions } from '@/hooks/usePermissions';
import { useAppearance } from '@/context/ThemeContext';
import { FestiveThemeSwitcher } from '@/components/ui/FestiveThemeSwitcher';
import { getErrorMessage } from '@/lib/utils';
import { SettingsNav, type SettingsNavItem } from './SettingsNav';
import { CompanyCategorySection } from './CompanyCategorySection';

const LeaveTypesSection = lazy(() =>
  import('./LeaveTypesSection').then((m) => ({ default: m.LeaveTypesSection })),
);
const PayrollGroupsSection = lazy(() =>
  import('./PayrollGroupsSection').then((m) => ({ default: m.PayrollGroupsSection })),
);
const CodeSetupSection = lazy(() =>
  import('./CodeSetupSection').then((m) => ({ default: m.CodeSetupSection })),
);
const PayComponentsSection = lazy(() =>
  import('./PayComponentsSection').then((m) => ({ default: m.PayComponentsSection })),
);
const SecuritySection = lazy(() =>
  import('./SecuritySection').then((m) => ({ default: m.SecuritySection })),
);
const SessionManagement = lazy(() =>
  import('@/components/security/SessionManagement').then((m) => ({ default: m.SessionManagement })),
);
const AppInstallCard = lazy(() =>
  import('@/components/pwa/AppInstallCard').then((m) => ({ default: m.AppInstallCard })),
);
const NotificationActivationCard = lazy(() =>
  import('@/components/pwa/NotificationActivationCard').then((m) => ({
    default: m.NotificationActivationCard,
  })),
);

const SECTION_ICONS: Record<string, LucideIcon> = {
  system: SlidersHorizontal,
  payroll: Calculator,
  statutory: Landmark,
  notifications: Bell,
  email: Mail,
  leave_types: CalendarCog,
  payroll_groups: Layers,
  code_setup: ListChecks,
  pay_components: Banknote,
  security: ShieldCheck,
  sessions: MonitorSmartphone,
  app: Smartphone,
};

const WORKSPACE_ORDER = ['system', 'payroll', 'statutory', 'notifications', 'email'];
const ACCOUNT_SECTIONS = ['security', 'sessions', 'app'];

export function SettingsPage() {
  const { t } = useTranslation();
  const { can } = usePermissions();
  const { canManageFestiveTheme } = useAppearance();
  const queryClient = useQueryClient();
  const toast = useToast();
  const confirm = useConfirm();
  const [searchParams, setSearchParams] = useSearchParams();
  const [edits, setEdits] = useState<Record<string, unknown>>({});

  const canManageLeaveTypes = can('manage_company_settings');
  const canManagePayrollGroups = can('manage_payroll_draft');

  useUnsavedChanges(Object.keys(edits).length > 0);

  const {
    data: settings,
    isLoading,
    isError,
    error: loadError,
    refetch,
  } = useQuery({
    queryKey: ['settings'],
    queryFn: () => getSettings(),
    enabled: canManageLeaveTypes,
  });

  const grouped = useMemo(() => {
    const map: Record<string, CompanySetting[]> = {};
    settings?.forEach((s) => {
      (map[s.category] ??= []).push(s);
    });
    return map;
  }, [settings]);

  const workspaceCategories = useMemo(
    () => [
      ...WORKSPACE_ORDER.filter((c) => grouped[c]?.length),
      ...Object.keys(grouped).filter((c) => !WORKSPACE_ORDER.includes(c) && grouped[c]?.length),
    ],
    [grouped],
  );

  const sections = useMemo<SettingsNavItem[]>(
    () => [
      ...workspaceCategories.map((c) => ({
        id: c,
        label: t(`settings.sections.${c}.label`, { defaultValue: c }),
        icon: SECTION_ICONS[c] ?? SlidersHorizontal,
        group: 'Workspace' as const,
      })),
      ...(canManageLeaveTypes
        ? [
            {
              id: 'leave_types',
              label: t('settings.sections.leave_types.label'),
              icon: SECTION_ICONS.leave_types,
              group: 'Workspace' as const,
            },
          ]
        : []),
      ...(canManagePayrollGroups
        ? [
            {
              id: 'payroll_groups',
              label: t('settings.sections.payroll_groups.label'),
              icon: SECTION_ICONS.payroll_groups,
              group: 'Workspace' as const,
            },
            {
              id: 'pay_components',
              label: t('settings.sections.pay_components.label'),
              icon: SECTION_ICONS.pay_components,
              group: 'Workspace' as const,
            },
          ]
        : []),
      ...(canManageLeaveTypes
        ? [
            {
              id: 'code_setup',
              label: t('settings.sections.code_setup.label'),
              icon: SECTION_ICONS.code_setup,
              group: 'Workspace' as const,
            },
          ]
        : []),
      ...ACCOUNT_SECTIONS.map((id) => ({
        id,
        label: t(`settings.sections.${id}.label`),
        icon: SECTION_ICONS[id],
        group: 'Account' as const,
      })),
    ],
    [workspaceCategories, canManageLeaveTypes, canManagePayrollGroups, t],
  );

  const requested = searchParams.get('section');
  const active = sections.some((s) => s.id === requested)
    ? requested!
    : (sections[0]?.id ?? 'security');

  const mutation = useMutation({
    mutationFn: (updates: SettingUpdate[]) => bulkUpdateSettings(updates),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      setEdits({});
      toast.success(t('common.saved'));
    },
    onError: (err: unknown) => {
      toast.error(getErrorMessage(err, t('settings.saveFailed')));
    },
  });

  const activeEdits = () =>
    Object.entries(edits)
      .filter(([key]) => key.startsWith(active + '/'))
      .map(([key, value]) => {
        const [category, settingKey] = key.split('/', 2);
        return { category, key: settingKey, value };
      });

  const handleSave = () => {
    const updates = activeEdits();
    if (updates.length > 0) mutation.mutate(updates);
  };

  const handleDiscard = () =>
    setEdits((prev) =>
      Object.fromEntries(Object.entries(prev).filter(([k]) => !k.startsWith(active + '/'))),
    );

  const handleSelectSection = async (id: string) => {
    if (id === active) return;
    if (activeEdits().length > 0) {
      const ok = await confirm({
        title: t('common.discard'),
        description: t('settings.discardConfirm'),
        confirmLabel: t('common.discard'),
        variant: 'warning',
      });
      if (!ok) return;
      handleDiscard();
    }
    setSearchParams({ section: id });
  };

  const isWorkspace = workspaceCategories.includes(active);

  if (canManageLeaveTypes && isLoading) {
    return (
      <div className="space-y-6">
        <PageHeader title={t('settings.title')} subtitle={t('settings.subtitle')} />
        <div role="status" aria-label={t('common.loading')} className="lg:grid lg:grid-cols-[220px_1fr] lg:gap-6 lg:items-start">
          <div className="flex lg:flex-col gap-2 overflow-x-auto scrollbar-thin">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-10 w-28 lg:w-full rounded-lg shrink-0" />
            ))}
          </div>
          <div className="card space-y-4 mt-4 lg:mt-0 min-w-0">
            <Skeleton className="h-6 w-44" />
            <Skeleton className="h-14 w-full rounded-lg" />
            <Skeleton className="h-14 w-full rounded-lg" />
            <Skeleton className="h-14 w-full rounded-lg" />
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('settings.title')}
        subtitle={t('settings.subtitle')}
      />

      {canManageLeaveTypes && isError && (
        <div className="card">
          <EmptyState
            compact
            icon={AlertTriangle}
            title={t('settings.loadFailed')}
            description={getErrorMessage(loadError, t('common.error'))}
            action={
              <button type="button" onClick={() => refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        </div>
      )}

      <div className="lg:grid lg:grid-cols-[220px_1fr] lg:gap-6 lg:items-start">
        <SettingsNav
          sections={sections}
          active={active}
          onSelect={(id) => { void handleSelectSection(id); }}
        />

        <div className="mt-4 lg:mt-0 min-w-0">
          {isWorkspace ? (
            <div className="space-y-6">
              {active === 'system' && canManageFestiveTheme && (
                <section className="card space-y-4">
                  <div>
                    <h2 className="section-title">{t('settings.theme.title')}</h2>
                    <p className="text-sm text-[var(--muted-foreground)] mt-1">
                      {t('settings.theme.description')}
                    </p>
                  </div>
                  <div className="max-w-md">
                    <FestiveThemeSwitcher variant="panel" showHint={false} />
                  </div>
                </section>
              )}
              <CompanyCategorySection
                title={t(`settings.sections.${active}.label`, { defaultValue: active })}
                description={t(`settings.sections.${active}.description`, { defaultValue: '' })}
                settings={grouped[active] ?? []}
                edits={edits}
                onEdit={(s, v) => setEdits((prev) => ({ ...prev, [`${s.category}/${s.key}`]: v }))}
                onSave={handleSave}
                onDiscard={handleDiscard}
                saving={mutation.isPending}
              />
            </div>
          ) : (
            <Suspense
              fallback={
                <div role="status" aria-label={t('common.loading')}>
                  <Skeleton className="h-48 w-full rounded-lg" />
                </div>
              }
            >
              {active === 'leave_types' ? (
                <LeaveTypesSection />
              ) : active === 'payroll_groups' ? (
                <PayrollGroupsSection />
              ) : active === 'code_setup' ? (
                <CodeSetupSection />
              ) : active === 'pay_components' ? (
                <PayComponentsSection />
              ) : (
                <>
                  <div className="section-header">
                    <div>
                      <h2 className="section-title">{t(`settings.sections.${active}.label`)}</h2>
                      <p className="text-sm text-[var(--muted-foreground)] mt-1">
                        {t(`settings.sections.${active}.description`)}
                      </p>
                    </div>
                  </div>
                  {active === 'security' ? (
                    <SecuritySection />
                  ) : active === 'sessions' ? (
                    <SessionManagement />
                  ) : (
                    <div className="space-y-6">
                      <AppInstallCard />
                      <NotificationActivationCard />
                    </div>
                  )}
                </>
              )}
            </Suspense>
          )}
        </div>
      </div>
    </div>
  );
}
