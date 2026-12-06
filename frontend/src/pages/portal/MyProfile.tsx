import { useEffect, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { User, MapPin, Briefcase, Shield, CreditCard, Eye, EyeOff, AlertTriangle } from 'lucide-react';
import { getMyProfile } from '@/api/portal';
import { formatMYR, formatDate, getErrorMessage } from '@/lib/utils';
import { useAuth } from '@/context/AuthContext';
import { ChangePasswordCard } from '@/components/security/ChangePasswordCard';
import { TwoFactorSetup } from '@/components/security/TwoFactorSetup';
import { PasskeyManagement } from '@/components/security/PasskeyManagement';
import { SessionManagement } from '@/components/security/SessionManagement';
import { LinkedAccounts } from '@/components/security/LinkedAccounts';
import { AppInstallCard } from '@/components/pwa/AppInstallCard';
import { NotificationActivationCard } from '@/components/pwa/NotificationActivationCard';
import { CheckInCard } from '@/components/attendance/CheckInCard';
import { ProfileChangeRequestsCard } from '@/components/portal/ProfileChangeRequestsCard';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { CopyButton } from '@/components/ui/CopyButton';

type Profile = NonNullable<Awaited<ReturnType<typeof getMyProfile>>>;
type MobileTab = 'personal' | 'statutory' | 'security';

function maskSensitive(value: string | null | undefined, revealed: boolean): string | null | undefined {
  if (!value || revealed) return value;
  const trimmed = value.trim();
  if (trimmed.length <= 4) return '••••';
  return `•••• •••• ${trimmed.slice(-4)}`;
}

const Field = ({
  label,
  value,
  copyValue,
}: {
  label: string;
  value: string | null | undefined;
  copyValue?: string | null;
}) => (
  <div className="py-3 flex flex-col gap-0.5 sm:flex-row sm:items-start sm:justify-between sm:gap-4">
    <span className="text-xs sm:text-sm text-[var(--muted-foreground)] sm:min-w-[140px] shrink-0">{label}</span>
    <span className="inline-flex items-center gap-1 text-sm font-medium text-[var(--foreground)] sm:justify-end sm:text-right min-w-0 break-words tabular-nums">
      <span className="min-w-0 break-words">{value || '—'}</span>
      {copyValue && <CopyButton value={copyValue} label={label} />}
    </span>
  </div>
);

const SectionIcon = ({ icon: Icon, label, num }: { icon: React.ElementType; label: string; num: number }) => (
  <div className="section-header">
    <span className="section-number">{num}</span>
    <div className="flex items-center gap-2">
      <Icon className="w-4 h-4 text-gray-500 dark:text-slate-400" aria-hidden="true" />
      <span className="section-title">{label}</span>
    </div>
  </div>
);

function SecurityAndAppCards() {
  return (
    <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 items-start">
      <AppInstallCard />
      <NotificationActivationCard />
      <div className="space-y-6">
        <ChangePasswordCard />
        <LinkedAccounts />
      </div>
      <div className="space-y-6">
        <TwoFactorSetup />
        <PasskeyManagement />
      </div>
      <div className="lg:col-span-2">
        <SessionManagement />
      </div>
    </div>
  );
}

function ProfileDetails({
  profile,
  mobileTab,
  setMobileTab,
  revealed,
}: {
  profile: Profile;
  mobileTab: MobileTab;
  setMobileTab: (tab: MobileTab) => void;
  revealed: boolean;
}) {
  const { t } = useTranslation();

  const enumLabel = (group: string, value: string | null | undefined) =>
    value ? t(`enums.${group}.${value}`, { defaultValue: value }) : null;

  const tabs: { key: MobileTab; label: string }[] = [
    { key: 'personal', label: t('ux.profile.tabPersonal') },
    { key: 'statutory', label: t('ux.profile.tabStatutory') },
    { key: 'security', label: t('ux.profile.tabSecurity') },
  ];

  return (
    <>
      <div
        className={`p-3 bg-amber-50 dark:bg-amber-500/10 text-amber-700 dark:text-amber-300 text-sm rounded-xl border border-amber-100 dark:border-amber-500/25 ${
          mobileTab === 'security' ? 'hidden lg:block' : ''
        }`}
      >
        {t('portal.profile.managedByAdmin')}
      </div>

      {/* Mobile section tabs to prevent long multi-card scroll */}
      <div className="lg:hidden grid grid-cols-3 gap-1 rounded-xl bg-[var(--card)] border border-[var(--border)] p-1">
        {tabs.map((item) => {
          const active = mobileTab === item.key;
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => setMobileTab(item.key)}
              aria-pressed={active}
              className={`min-h-11 rounded-lg px-2 py-2 text-xs font-semibold leading-tight text-center transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                active
                  ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                  : 'text-[var(--muted-foreground)] hover:text-[var(--foreground)]'
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6 items-start">
        {/* Personal Information */}
        <div className={`card ${mobileTab !== 'personal' ? 'hidden lg:block' : ''}`}>
          <SectionIcon icon={User} label={t('employees.form.personalInfo')} num={1} />
          <div className="divide-y divide-gray-100 dark:divide-slate-800">
            <Field label={t('portal.profile.fullName')} value={profile.full_name} />
            <Field label={t('employees.form.icNumber')} value={maskSensitive(profile.ic_number, revealed)} copyValue={revealed ? profile.ic_number : null} />
            <Field label={t('portal.profile.passportNumber')} value={maskSensitive(profile.passport_number, revealed)} copyValue={revealed ? profile.passport_number : null} />
            <Field label={t('employees.fields.dateOfBirth')} value={profile.date_of_birth ? formatDate(profile.date_of_birth) : null} />
            <Field label={t('employees.fields.gender')} value={enumLabel('gender', profile.gender)} />
            <Field label={t('employees.fields.race')} value={enumLabel('race', profile.race)} />
            <Field label={t('employees.fields.nationality')} value={profile.nationality} />
            <Field label={t('employees.fields.maritalStatus')} value={enumLabel('maritalStatus', profile.marital_status)} />
            <Field label={t('employees.fields.phone')} value={profile.phone} />
            <Field label={t('employees.fields.email')} value={profile.email} />
          </div>
        </div>

        {/* Address + Employment */}
        <div className={`space-y-6 ${mobileTab !== 'personal' ? 'hidden lg:block' : ''}`}>
          <div className="card">
            <SectionIcon icon={MapPin} label={t('portal.profile.address')} num={2} />
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              <Field label={t('employees.form.addressLine1')} value={profile.address_line1} />
              <Field label={t('employees.form.addressLine2')} value={profile.address_line2} />
              <Field label={t('employees.form.city')} value={profile.city} />
              <Field label={t('employees.form.state')} value={profile.state} />
              <Field label={t('employees.form.postcode')} value={profile.postcode} />
            </div>
          </div>

          <div className="card">
            <SectionIcon icon={Briefcase} label={t('employees.form.employmentDetails')} num={3} />
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              <Field label={t('employees.form.employeeNumber')} value={profile.employee_number} copyValue={profile.employee_number} />
              <Field label={t('employees.fields.department')} value={profile.department} />
              <Field label={t('employees.fields.designation')} value={profile.designation} />
              <Field label={t('employees.fields.employmentType')} value={enumLabel('employmentType', profile.employment_type)} />
              <Field label={t('employees.fields.dateJoined')} value={formatDate(profile.date_joined)} />
              <Field label={t('employees.fields.confirmationDate')} value={profile.confirmation_date ? formatDate(profile.confirmation_date) : null} />
              {profile.date_resigned && (
                <Field label={t('portal.profile.resignDate')} value={formatDate(profile.date_resigned)} />
              )}
            </div>
          </div>
        </div>

        {/* Statutory + Banking */}
        <div className={`space-y-6 ${mobileTab !== 'statutory' ? 'hidden lg:block' : ''}`}>
          <div className="card">
            <SectionIcon icon={Shield} label={t('portal.profile.statutoryDetails')} num={4} />
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              <Field label={t('portal.profile.immigrationStatus')} value={enumLabel('residency', profile.residency_status)} />
              <Field label={t('employees.fields.epfNumber')} value={maskSensitive(profile.epf_number, revealed)} copyValue={revealed ? profile.epf_number : null} />
              <Field label={t('employees.fields.epfCategory')} value={enumLabel('epfCategory', profile.epf_category)} />
              <Field label={t('portal.profile.tin')} value={maskSensitive(profile.tax_identification_number, revealed)} copyValue={revealed ? profile.tax_identification_number : null} />
              <Field label={t('employees.fields.socsoNumber')} value={maskSensitive(profile.socso_number, revealed)} copyValue={revealed ? profile.socso_number : null} />
              <Field label={t('employees.fields.eisNumber')} value={maskSensitive(profile.eis_number, revealed)} copyValue={revealed ? profile.eis_number : null} />
              <Field label={t('employees.fields.workingSpouse')} value={profile.working_spouse ? t('common.yes') : t('common.no')} />
              <Field label={t('employees.fields.children')} value={String(profile.num_children ?? 0)} />
              <Field label={t('employees.fields.muslim')} value={profile.is_muslim ? t('common.yes') : t('common.no')} />
              {profile.zakat_eligible && (
                <Field label={t('employees.fields.zakatMonthly')} value={formatMYR(profile.zakat_monthly_amount ?? 0)} />
              )}
            </div>
          </div>

          <div className="card">
            <SectionIcon icon={CreditCard} label={t('employees.form.bankingDetails')} num={5} />
            <div className="divide-y divide-gray-100 dark:divide-slate-800">
              <Field label={t('employees.form.bankName')} value={profile.bank_name} />
              <Field label={t('employees.form.accountNumber')} value={maskSensitive(profile.bank_account_number, revealed)} copyValue={revealed ? profile.bank_account_number : null} />
            </div>
          </div>
        </div>
      </div>

      <div className={mobileTab === 'security' ? 'hidden lg:block' : ''}>
        <ProfileChangeRequestsCard profile={profile} />
      </div>

      {/* Security & Devices */}
      <section
        id="security"
        aria-labelledby="profile-security-heading"
        className={`space-y-4 lg:pt-4 lg:border-t lg:border-gray-200/70 dark:lg:border-slate-800/80 ${
          mobileTab !== 'security' ? 'hidden lg:block' : ''
        }`}
      >
        <h2 id="profile-security-heading" className="sr-only lg:not-sr-only section-title">
          {t('ux.profile.tabSecurity')}
        </h2>
        <SecurityAndAppCards />
      </section>
    </>
  );
}

export function MyProfile() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const hasEmployee = Boolean(user?.employee_id);
  const [searchParams] = useSearchParams();
  const section = searchParams.get('section');
  const initialTab: MobileTab =
    section === 'security' || section === 'statutory' ? section : 'personal';
  const [mobileTab, setMobileTab] = useState<MobileTab>(initialTab);
  const [revealed, setRevealed] = useState(false);

  useEffect(() => {
    setMobileTab(initialTab);
    if (initialTab === 'security') {
      document.getElementById('security')?.scrollIntoView?.({ behavior: 'smooth', block: 'start' });
    }
  }, [initialTab]);

  const {
    data: profile,
    isLoading,
    isError,
    error,
    refetch,
  } = useQuery({
    queryKey: ['my-profile'],
    queryFn: getMyProfile,
    enabled: hasEmployee,
  });

  const pageTitle = profile?.full_name || user?.full_name || t('common.employee');

  return (
    <div className="space-y-6">
      <PageHeader
        className="mb-0"
        title={pageTitle}
        subtitle={t('portal.profile.subtitle')}
        actions={
          profile ? (
            <button
              type="button"
              onClick={() => setRevealed((prev) => !prev)}
              aria-pressed={revealed}
              className={`btn-secondary w-full sm:w-auto min-h-11 sm:min-h-10 !py-2 text-xs ${
                mobileTab === 'security' ? 'hidden lg:inline-flex' : 'inline-flex'
              }`}
            >
              {revealed ? (
                <EyeOff className="w-3.5 h-3.5" aria-hidden="true" />
              ) : (
                <Eye className="w-3.5 h-3.5" aria-hidden="true" />
              )}
              {revealed ? t('ux.profile.hideSensitive') : t('ux.profile.showSensitive')}
            </button>
          ) : undefined
        }
      />

      <CheckInCard />

      {!hasEmployee ? (
        <SecurityAndAppCards />
      ) : isLoading ? (
        <div role="status" aria-busy="true" aria-label={t('common.loading')} className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          <div className="card space-y-3">
            <Skeleton className="h-5 w-40" />
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-5/6" />
            <Skeleton className="h-4 w-4/6" />
          </div>
          <div className="card space-y-3">
            <Skeleton className="h-5 w-36" />
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-3/4" />
          </div>
          <div className="card space-y-3">
            <Skeleton className="h-5 w-44" />
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-2/3" />
          </div>
        </div>
      ) : isError ? (
        <div className="space-y-6">
          <div role="alert" className="card border-red-200 dark:border-red-500/30">
            <EmptyState
              icon={AlertTriangle}
              title={t('portal.profile.loadFailed')}
              description={getErrorMessage(error, t('portal.profile.loadFailed'))}
              action={
                <button type="button" onClick={() => void refetch()} className="btn-primary">
                  {t('common.retry')}
                </button>
              }
            />
          </div>
          <SecurityAndAppCards />
        </div>
      ) : !profile ? (
        <div className="space-y-6">
          <div className="card">
            <EmptyState icon={User} title={t('portal.profile.notFound')} />
          </div>
          <SecurityAndAppCards />
        </div>
      ) : (
        <ProfileDetails
          profile={profile}
          mobileTab={mobileTab}
          setMobileTab={setMobileTab}
          revealed={revealed}
        />
      )}
    </div>
  );
}
