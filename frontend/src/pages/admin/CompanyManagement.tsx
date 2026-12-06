import { useState } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, Plus, Building2, Loader2, Pencil, Trash2 } from 'lucide-react';
import { listCompanies, createCompany, updateCompanyAdmin, deleteCompany, getMyCompanies } from '@/api/admin';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { FormField } from '@/components/ui/FormField';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { hasAnyRole } from '@/lib/roles';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import type { Company, CreateCompanyRequest, StepUpCredentials, UpdateCompanyRequest } from '@/types';

export function CompanyManagement() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { user: currentUser, setSession, switchCompany } = useAuth();
  const actorTwoFactorEnabled = Boolean(currentUser?.two_factor_enabled);
  const canOfferSwitch = hasAnyRole(currentUser, ['super_admin']);
  const toast = useToast();
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [editCompany, setEditCompany] = useState<Company | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Company | null>(null);
  const [deleteConfirmName, setDeleteConfirmName] = useState('');
  const [deleteActorPassword, setDeleteActorPassword] = useState('');
  const [deleteActorTotpCode, setDeleteActorTotpCode] = useState('');
  const [form, setForm] = useState<CreateCompanyRequest>({ name: '' });
  const [error, setError] = useState('');

  const {
    data: companies,
    isLoading,
    isError,
    error: queryError,
    refetch,
  } = useQuery({
    queryKey: ['admin-companies'],
    queryFn: listCompanies,
  });

  const { data: myCompanies = [] } = useQuery({
    queryKey: ['my-companies'],
    queryFn: getMyCompanies,
    enabled: canOfferSwitch,
  });

  const canSwitchTo = (companyId: string) =>
    canOfferSwitch &&
    myCompanies.some((company) => company.id === companyId) &&
    companyId !== currentUser?.company_id;

  const handleSwitchTo = async (company: Company) => {
    setSwitchingId(company.id);
    try {
      await switchCompany(company.id);
    } catch (err) {
      toast.error(getErrorMessage(err));
    } finally {
      setSwitchingId(null);
    }
  };

  const createMutation = useMutation({
    mutationFn: createCompany,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['admin-companies'] });
      queryClient.invalidateQueries({ queryKey: ['my-companies'] });
      toast.success(t('companies.createSuccess'));
      setShowCreate(false);
      setForm({ name: '' });
      setError('');
    },
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('companies.createFailed')));
    },
  });

  const deleteMutation = useMutation({
    mutationFn: ({ id, stepUp }: { id: string; stepUp: StepUpCredentials }) => deleteCompany(id, stepUp),
    onSuccess: (data) => {
      if (data?.token && data?.user) {
        setSession(data.token, data.user);
      }
      queryClient.invalidateQueries({ queryKey: ['admin-companies'] });
      queryClient.invalidateQueries({ queryKey: ['my-companies'] });
      toast.success(t('companies.deleteSuccess'));
      setDeleteTarget(null);
      setDeleteConfirmName('');
      setDeleteActorPassword('');
      setDeleteActorTotpCode('');
      setError('');
    },
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('companies.deleteFailed')));
    },
  });

  const handleSubmit = (e?: React.FormEvent) => {
    e?.preventDefault();
    if (!form.name.trim()) {
      setError(t('companies.nameRequired'));
      return;
    }
    setError('');
    createMutation.mutate(form);
  };

  if (isLoading) {
    return (
      <div className="space-y-6">
        <PageHeader title={t('companies.title')} subtitle={t('companies.subtitle')} />
        <div role="status" aria-label={t('common.loading')} className="card space-y-4">
          <Skeleton className="h-6 w-48" />
          <Skeleton className="h-12 w-full rounded-xl" />
          <Skeleton className="h-12 w-full rounded-xl" />
          <Skeleton className="h-12 w-full rounded-xl" />
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title={t('companies.title')}
        subtitle={t('companies.subtitle')}
        actions={
          <button
            type="button"
            onClick={() => {
              setForm({ name: '' });
              setError('');
              setShowCreate(true);
            }}
            className="btn-primary w-full sm:w-auto"
          >
            <Plus className="w-4 h-4" aria-hidden="true" /> {t('companies.add')}
          </button>
        }
      />

      {/* Companies List / Table */}
      <div className="card p-0 overflow-hidden">
        {isError ? (
          <EmptyState
            icon={AlertTriangle}
            title={t('companies.loadFailed')}
            description={getErrorMessage(queryError, t('common.error'))}
            action={
              <button type="button" onClick={() => refetch()} className="btn-secondary">
                {t('common.retry')}
              </button>
            }
          />
        ) : !companies || companies.length === 0 ? (
          <EmptyState
            icon={Building2}
            title={t('companies.empty')}
            action={
              <button
                type="button"
                onClick={() => {
                  setForm({ name: '' });
                  setError('');
                  setShowCreate(true);
                }}
                className="btn-primary"
              >
                <Plus className="w-4 h-4" aria-hidden="true" /> {t('companies.add')}
              </button>
            }
          />
        ) : (
          <>
            {/* Mobile cards */}
            <div className="sm:hidden divide-y divide-gray-100 dark:divide-slate-800">
              {companies.map((c) => (
                <div key={c.id} className="p-4 space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <p className="font-semibold text-gray-900 dark:text-slate-100 break-words">{c.name}</p>
                      <p className="text-xs text-gray-600 dark:text-slate-400 mt-0.5 break-all">
                        {c.email || c.phone || c.registration_number || '—'}
                      </p>
                    </div>
                    <span className={`badge shrink-0 ${c.is_active !== false ? 'badge-approved' : 'badge-rejected'}`}>
                      {c.is_active !== false ? t('common.active') : t('common.inactive')}
                    </span>
                  </div>
                  <div className="grid grid-cols-2 gap-2 text-xs text-gray-600 dark:text-slate-400">
                    <div>
                      <span className="font-medium text-gray-700 dark:text-slate-300">{t('companies.regNo')}: </span>
                      <span>{c.registration_number || '—'}</span>
                    </div>
                    <div>
                      <span className="font-medium text-gray-700 dark:text-slate-300">{t('companies.taxNo')}: </span>
                      <span>{c.tax_number || '—'}</span>
                    </div>
                  </div>
                  <div className="flex flex-wrap gap-2 pt-1">
                    {canSwitchTo(c.id) && (
                      <button
                        type="button"
                        onClick={() => void handleSwitchTo(c)}
                        disabled={switchingId === c.id}
                        aria-label={t('companies.switchToName', { name: c.name })}
                        className="btn-secondary flex-1 min-h-11 text-sm inline-flex items-center justify-center gap-1.5 disabled:opacity-50"
                      >
                        {switchingId === c.id ? (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                        ) : (
                          <Building2 className="w-3.5 h-3.5" aria-hidden="true" />
                        )}
                        <span>{switchingId === c.id ? t('common.switching') : t('companies.switchTo')}</span>
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => setEditCompany(c)}
                      aria-label={t('common.editName', { name: c.name })}
                      className="btn-secondary flex-1 min-h-11 text-sm inline-flex items-center justify-center gap-1.5"
                    >
                      <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                      <span>{t('common.edit')}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setError('');
                        setDeleteConfirmName('');
                        setDeleteTarget(c);
                      }}
                      aria-label={t('common.deleteName', { name: c.name })}
                      className="flex-1 min-h-11 px-3 py-2 text-sm font-medium text-red-700 dark:text-red-300 border border-red-200 dark:border-red-500/30 rounded-xl hover:bg-red-50 dark:hover:bg-red-500/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors inline-flex items-center justify-center gap-1.5"
                    >
                      <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                      <span>{t('common.delete')}</span>
                    </button>
                  </div>
                </div>
              ))}
            </div>

            {/* Desktop table */}
            <div className="hidden sm:block overflow-x-auto">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>{t('companies.name')}</th>
                    <th>{t('companies.regNo')}</th>
                    <th>{t('companies.taxNo')}</th>
                    <th>{t('common.email')}</th>
                    <th>{t('companies.phone')}</th>
                    <th className="text-center">{t('common.status')}</th>
                    <th className="text-center">{t('common.actions')}</th>
                  </tr>
                </thead>
                <tbody>
                  {companies.map((c) => (
                    <tr key={c.id}>
                      <td><span className="font-semibold text-gray-900 dark:text-slate-100">{c.name}</span></td>
                      <td className="text-gray-600 dark:text-slate-300">{c.registration_number || '—'}</td>
                      <td className="text-gray-600 dark:text-slate-300">{c.tax_number || '—'}</td>
                      <td className="text-gray-600 dark:text-slate-300 break-all">{c.email || '—'}</td>
                      <td className="text-gray-600 dark:text-slate-300">{c.phone || '—'}</td>
                      <td className="text-center">
                        <span className={`badge ${c.is_active !== false ? 'badge-approved' : 'badge-rejected'}`}>
                          {c.is_active !== false ? t('common.active') : t('common.inactive')}
                        </span>
                      </td>
                      <td className="text-center whitespace-nowrap">
                        <div className="inline-flex items-center justify-center gap-1">
                          {canSwitchTo(c.id) && (
                            <button
                              type="button"
                              onClick={() => void handleSwitchTo(c)}
                              disabled={switchingId === c.id}
                              aria-label={t('companies.switchToName', { name: c.name })}
                              className="text-sm text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-slate-100 min-h-10 min-w-10 sm:min-h-8 sm:min-w-8 px-2.5 py-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors inline-flex items-center gap-1 disabled:opacity-50"
                            >
                              {switchingId === c.id ? (
                                <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                              ) : (
                                <Building2 className="w-3.5 h-3.5" aria-hidden="true" />
                              )}
                              <span>{switchingId === c.id ? t('common.switching') : t('companies.switchTo')}</span>
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => setEditCompany(c)}
                            aria-label={t('common.editName', { name: c.name })}
                            className="text-sm text-gray-600 dark:text-slate-300 hover:text-gray-900 dark:hover:text-slate-100 min-h-10 min-w-10 sm:min-h-8 sm:min-w-8 px-2.5 py-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors inline-flex items-center gap-1"
                          >
                            <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                            <span>{t('common.edit')}</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setError('');
                              setDeleteConfirmName('');
                              setDeleteTarget(c);
                            }}
                            aria-label={t('common.deleteName', { name: c.name })}
                            className="text-sm text-red-700 dark:text-red-400 hover:text-red-800 dark:hover:text-red-300 min-h-10 min-w-10 sm:min-h-8 sm:min-w-8 px-2.5 py-1.5 rounded-lg hover:bg-red-50 dark:hover:bg-red-500/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors inline-flex items-center gap-1"
                          >
                            <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
                            <span>{t('common.delete')}</span>
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
      </div>

      {/* Create Company Modal */}
      <Modal
        open={showCreate}
        onClose={() => { if (!createMutation.isPending) { setShowCreate(false); setForm({ name: '' }); setError(''); } }}
        title={t('companies.createTitle')}
        maxWidth="max-w-lg"
        footer={
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <button
              type="button"
              disabled={createMutation.isPending}
              onClick={() => { setShowCreate(false); setForm({ name: '' }); setError(''); }}
              className="btn-secondary w-full sm:w-auto"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              form="create-company-form"
              disabled={createMutation.isPending}
              className="btn-primary w-full sm:w-auto inline-flex items-center justify-center gap-2"
            >
              {createMutation.isPending ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  {t('common.creating')}
                </>
              ) : (
                t('companies.createTitle')
              )}
            </button>
          </div>
        }
      >
        <form id="create-company-form" onSubmit={handleSubmit} className="space-y-4">
          {error && <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/25">{error}</div>}
          <FormField label={t('companies.name')} required>
            {(aria) => (
              <input
                {...aria}
                value={form.name}
                onChange={(e) => setForm((p) => ({ ...p, name: e.target.value }))}
                className="form-input"
                placeholder={t('companies.namePlaceholder')}
              />
            )}
          </FormField>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label={t('companies.regNoSsm')}>
              {(aria) => (
                <input
                  {...aria}
                  value={form.registration_number || ''}
                  onChange={(e) => setForm((p) => ({ ...p, registration_number: e.target.value || undefined }))}
                  className="form-input"
                  placeholder={t('companies.regNoPlaceholder')}
                />
              )}
            </FormField>
            <FormField label={t('companies.taxNoLhdn')}>
              {(aria) => (
                <input
                  {...aria}
                  value={form.tax_number || ''}
                  onChange={(e) => setForm((p) => ({ ...p, tax_number: e.target.value || undefined }))}
                  className="form-input"
                  placeholder={t('companies.taxNoPlaceholder')}
                />
              )}
            </FormField>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label={t('common.email')}>
              {(aria) => (
                <input
                  {...aria}
                  value={form.email || ''}
                  onChange={(e) => setForm((p) => ({ ...p, email: e.target.value || undefined }))}
                  className="form-input"
                  placeholder={t('companies.emailPlaceholder')}
                />
              )}
            </FormField>
            <FormField label={t('companies.phone')}>
              {(aria) => (
                <input
                  {...aria}
                  value={form.phone || ''}
                  onChange={(e) => setForm((p) => ({ ...p, phone: e.target.value || undefined }))}
                  className="form-input"
                  placeholder={t('companies.phonePlaceholder')}
                />
              )}
            </FormField>
          </div>
        </form>
      </Modal>

      {/* Delete Company Confirmation Modal */}
      <Modal
        open={deleteTarget !== null}
        onClose={() => {
          if (!deleteMutation.isPending) {
            setDeleteTarget(null);
            setDeleteConfirmName('');
            setDeleteActorPassword('');
            setDeleteActorTotpCode('');
            setError('');
          }
        }}
        title={t('companies.deleteTitle')}
        maxWidth="max-w-md"
        footer={
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <button
              type="button"
              disabled={deleteMutation.isPending}
              onClick={() => {
                setDeleteTarget(null);
                setDeleteConfirmName('');
                setDeleteActorPassword('');
                setDeleteActorTotpCode('');
                setError('');
              }}
              className="btn-secondary w-full sm:w-auto"
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              onClick={() =>
                deleteTarget &&
                deleteMutation.mutate({
                  id: deleteTarget.id,
                  stepUp: {
                    actor_password: deleteActorPassword,
                    ...(actorTwoFactorEnabled && deleteActorTotpCode.trim()
                      ? { actor_totp_code: deleteActorTotpCode.trim() }
                      : {}),
                  },
                })
              }
              disabled={
                !deleteTarget ||
                deleteConfirmName !== deleteTarget.name ||
                !deleteActorPassword ||
                (actorTwoFactorEnabled && !deleteActorTotpCode.trim()) ||
                deleteMutation.isPending
              }
              className="w-full sm:w-auto inline-flex items-center justify-center gap-2 px-4 py-2 min-h-[44px] text-sm font-semibold text-white bg-red-600 rounded-xl hover:bg-red-700 disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-red-500 transition-colors"
            >
              {deleteMutation.isPending ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  {t('common.deleting')}
                </>
              ) : (
                t('companies.deleteTitle')
              )}
            </button>
          </div>
        }
      >
        {deleteTarget && (
          <div className="space-y-4">
            {error && (
              <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/25">
                {error}
              </div>
            )}
            <div className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/25">
              <Trans i18nKey="companies.deleteWarning" values={{ name: deleteTarget.name }} components={{ b: <strong /> }} />
            </div>
            <div>
              <label htmlFor="delete-company-confirm" className="form-label">
                <Trans i18nKey="companies.deleteConfirmLabel" values={{ name: deleteTarget.name }} components={{ b: <strong /> }} />
              </label>
              <input
                id="delete-company-confirm"
                value={deleteConfirmName}
                onChange={(e) => setDeleteConfirmName(e.target.value)}
                className="form-input"
                placeholder={deleteTarget.name}
              />
            </div>
            <FormField label={t('users.confirmWithYourPassword')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="password"
                  value={deleteActorPassword}
                  onChange={(e) => setDeleteActorPassword(e.target.value)}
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
                    value={deleteActorTotpCode}
                    onChange={(e) => setDeleteActorTotpCode(e.target.value)}
                    placeholder="123456"
                    className="form-input text-center tracking-widest"
                    required
                  />
                )}
              </FormField>
            )}
          </div>
        )}
      </Modal>

      {/* Edit Company Modal */}
      {editCompany && (
        <EditCompanyModal
          company={editCompany}
          onClose={() => setEditCompany(null)}
          onUpdated={() => {
            queryClient.invalidateQueries({ queryKey: ['admin-companies'] });
            queryClient.invalidateQueries({ queryKey: ['my-companies'] });
            toast.success(t('companies.updateSuccess'));
            setEditCompany(null);
          }}
        />
      )}
    </div>
  );
}

/* ─── Edit Company Modal ─── */
function EditCompanyModal({
  company,
  onClose,
  onUpdated,
}: {
  company: Company;
  onClose: () => void;
  onUpdated: () => void;
}) {
  const [form, setForm] = useState<UpdateCompanyRequest>({
    name: company.name,
    registration_number: company.registration_number ?? '',
    tax_number: company.tax_number ?? '',
    epf_number: company.epf_number ?? '',
    socso_code: company.socso_code ?? '',
    eis_code: company.eis_code ?? '',
    hrdf_number: company.hrdf_number ?? '',
    address_line1: company.address_line1 ?? '',
    address_line2: company.address_line2 ?? '',
    city: company.city ?? '',
    state: company.state ?? '',
    postcode: company.postcode ?? '',
    country: company.country ?? '',
    phone: company.phone ?? '',
    email: company.email ?? '',
  });
  const { t } = useTranslation();
  const [error, setError] = useState('');
  const isDesktop = useMediaQuery('(min-width: 640px)', true);
  const [sectionTab, setSectionTab] = useState<'basic' | 'statutory' | 'address'>('basic');

  const mutation = useMutation({
    mutationFn: () => updateCompanyAdmin(company.id, form),
    onSuccess: onUpdated,
    onError: (err: unknown) => setError(getErrorMessage(err, t('companies.updateFailed'))),
  });

  const set = (key: keyof UpdateCompanyRequest, value: string) =>
    setForm((p) => ({ ...p, [key]: value }));

  return (
    <Modal
      open
      onClose={() => {
        if (!mutation.isPending) onClose();
      }}
      title={t('companies.editTitle')}
      maxWidth="max-w-2xl"
      footer={
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
          <button type="button" disabled={mutation.isPending} onClick={onClose} className="btn-secondary w-full sm:w-auto">
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form="edit-company-form"
            disabled={mutation.isPending}
            className="btn-primary w-full sm:w-auto inline-flex items-center justify-center gap-2"
          >
            {mutation.isPending ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                {t('common.saving')}
              </>
            ) : (
              t('common.saveChanges')
            )}
          </button>
        </div>
      }
    >
      <form
        id="edit-company-form"
        onSubmit={(e) => {
          e.preventDefault();
          if (!form.name?.trim()) {
            setError(t('companies.nameRequired'));
            setSectionTab('basic');
            return;
          }
          setError('');
          mutation.mutate();
        }}
        className="space-y-5"
      >
        {error && <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/25">{error}</div>}

        {!isDesktop && (
          <div className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-[var(--surface-subtle)] border border-[var(--border)]">
            {(
              [
                ['basic', t('companies.basicInfo')],
                ['statutory', t('companies.statutoryNumbers')],
                ['address', t('portal.profile.address')],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                aria-pressed={sectionTab === key}
                onClick={() => setSectionTab(key)}
                className={`min-h-11 px-2 py-2 rounded-lg text-xs font-medium transition-colors truncate focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  sectionTab === key
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] shadow-sm'
                    : 'text-[var(--muted-foreground)] hover:text-[var(--foreground)]'
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        )}

        {/* Basic Info */}
        {(isDesktop || sectionTab === 'basic') && (
          <div>
            <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">{t('companies.basicInfo')}</h3>
            <div className="space-y-4">
              <FormField label={t('companies.name')} required>
                {(aria) => <input {...aria} value={form.name || ''} onChange={(e) => set('name', e.target.value)} className="form-input" />}
              </FormField>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <FormField label={t('companies.regNoSsm')}>
                  {(aria) => <input {...aria} value={form.registration_number || ''} onChange={(e) => set('registration_number', e.target.value)} className="form-input" />}
                </FormField>
                <FormField label={t('companies.taxNoLhdn')}>
                  {(aria) => <input {...aria} value={form.tax_number || ''} onChange={(e) => set('tax_number', e.target.value)} className="form-input" />}
                </FormField>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <FormField label={t('common.email')}>
                  {(aria) => <input {...aria} value={form.email || ''} onChange={(e) => set('email', e.target.value)} className="form-input" />}
                </FormField>
                <FormField label={t('companies.phone')}>
                  {(aria) => <input {...aria} value={form.phone || ''} onChange={(e) => set('phone', e.target.value)} className="form-input" />}
                </FormField>
              </div>
            </div>
          </div>
        )}

        {/* Statutory */}
        {(isDesktop || sectionTab === 'statutory') && (
          <div>
            <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">{t('companies.statutoryNumbers')}</h3>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <FormField label={t('employees.fields.epfNumber')}>
                {(aria) => <input {...aria} value={form.epf_number || ''} onChange={(e) => set('epf_number', e.target.value)} className="form-input" />}
              </FormField>
              <FormField label={t('companies.socsoCode')}>
                {(aria) => <input {...aria} value={form.socso_code || ''} onChange={(e) => set('socso_code', e.target.value)} className="form-input" />}
              </FormField>
              <FormField label={t('companies.eisCode')}>
                {(aria) => <input {...aria} value={form.eis_code || ''} onChange={(e) => set('eis_code', e.target.value)} className="form-input" />}
              </FormField>
              <FormField label={t('companies.hrdfNumber')}>
                {(aria) => <input {...aria} value={form.hrdf_number || ''} onChange={(e) => set('hrdf_number', e.target.value)} className="form-input" />}
              </FormField>
            </div>
          </div>
        )}

        {/* Address */}
        {(isDesktop || sectionTab === 'address') && (
          <div>
            <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100 mb-3">{t('portal.profile.address')}</h3>
            <div className="space-y-4">
              <FormField label={t('employees.form.addressLine1')}>
                {(aria) => <input {...aria} value={form.address_line1 || ''} onChange={(e) => set('address_line1', e.target.value)} className="form-input" />}
              </FormField>
              <FormField label={t('employees.form.addressLine2')}>
                {(aria) => <input {...aria} value={form.address_line2 || ''} onChange={(e) => set('address_line2', e.target.value)} className="form-input" />}
              </FormField>
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
                <FormField label={t('employees.form.city')}>
                  {(aria) => <input {...aria} value={form.city || ''} onChange={(e) => set('city', e.target.value)} className="form-input" />}
                </FormField>
                <FormField label={t('employees.form.state')}>
                  {(aria) => <input {...aria} value={form.state || ''} onChange={(e) => set('state', e.target.value)} className="form-input" />}
                </FormField>
                <FormField label={t('employees.form.postcode')}>
                  {(aria) => <input {...aria} value={form.postcode || ''} onChange={(e) => set('postcode', e.target.value)} className="form-input" />}
                </FormField>
              </div>
            </div>
          </div>
        )}
      </form>
    </Modal>
  );
}
