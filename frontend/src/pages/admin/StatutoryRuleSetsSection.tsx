import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  Copy,
  Loader2,
  Scale,
  ShieldAlert,
  ShieldCheck,
} from 'lucide-react';
import {
  cloneStatutoryRuleSet,
  getStatutoryGovernance,
  retireStatutoryRuleSet,
  setPcbCalculatorGate,
  verifyStatutoryRuleSet,
  type StatutoryCoverageCheck,
  type StatutoryRuleSetSummary,
} from '@/api/platform';
import { EmptyState } from '@/components/ui/EmptyState';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { Skeleton } from '@/components/ui/Skeleton';
import { useAuth } from '@/context/AuthContext';
import { formatDate } from '@/lib/format';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

type DomainFilter = 'all' | 'epf' | 'socso' | 'eis' | 'pcb' | 'lindung_24h';

const DOMAIN_ORDER: DomainFilter[] = ['all', 'epf', 'socso', 'eis', 'pcb', 'lindung_24h'];

function domainBadgeLabel(t: (k: string) => string, code: string): string {
  switch (code) {
    case 'epf':
      return t('platformAdmin.statutory.domains.epf');
    case 'socso':
      return t('platformAdmin.statutory.domains.socso');
    case 'eis':
      return t('platformAdmin.statutory.domains.eis');
    case 'pcb':
      return t('platformAdmin.statutory.domains.pcb');
    case 'lindung_24h':
      return t('platformAdmin.statutory.domains.lindung24h');
    default:
      return code.toUpperCase();
  }
}

function StatusBadge({ status }: { status: string }) {
  const { t } = useTranslation();
  if (status === 'verified') {
    return (
      <span className="inline-flex items-center gap-1 rounded-full bg-emerald-50 dark:bg-emerald-500/15 px-2.5 py-0.5 text-xs font-medium text-emerald-700 dark:text-emerald-300">
        <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
        {t('platformAdmin.statutory.status.verified')}
      </span>
    );
  }
  if (status === 'retired') {
    return (
      <span className="inline-flex items-center gap-1 rounded-full bg-gray-100 dark:bg-slate-800 px-2.5 py-0.5 text-xs font-medium text-gray-600 dark:text-slate-300">
        <Archive className="w-3.5 h-3.5" aria-hidden="true" />
        {t('platformAdmin.statutory.status.retired')}
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1 rounded-full bg-amber-50 dark:bg-amber-500/15 px-2.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-300">
      <AlertTriangle className="w-3.5 h-3.5" aria-hidden="true" />
      {t('platformAdmin.statutory.status.prototype')}
    </span>
  );
}

function CoverageCard({
  title,
  coverage,
}: {
  title: string;
  coverage: StatutoryCoverageCheck;
}) {
  const { t } = useTranslation();
  const missingSet = useMemo(() => new Set(coverage.missing_domains), [coverage.missing_domains]);

  return (
    <div
      className={`rounded-xl border p-4 space-y-3 ${
        coverage.automatic_payroll_ready
          ? 'border-emerald-200 dark:border-emerald-500/30 bg-emerald-50/40 dark:bg-emerald-500/10'
          : 'border-amber-200 dark:border-amber-500/30 bg-amber-50/50 dark:bg-amber-500/10'
      }`}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <p className="text-xs font-semibold uppercase tracking-wider text-gray-600 dark:text-slate-300">
            {title}
          </p>
          <p className="text-sm font-medium text-gray-900 dark:text-slate-100 tabular-nums">
            {formatDate(coverage.effective_date)}
          </p>
        </div>
        <span
          className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-semibold ${
            coverage.automatic_payroll_ready
              ? 'bg-emerald-100 dark:bg-emerald-500/20 text-emerald-800 dark:text-emerald-200'
              : 'bg-amber-100 dark:bg-amber-500/20 text-amber-800 dark:text-amber-200'
          }`}
        >
          {coverage.automatic_payroll_ready ? (
            <>
              <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
              {t('platformAdmin.statutory.coverage.ready')}
            </>
          ) : (
            <>
              <ShieldAlert className="w-3.5 h-3.5" aria-hidden="true" />
              {t('platformAdmin.statutory.coverage.blocked')}
            </>
          )}
        </span>
      </div>

      <div className="flex flex-wrap gap-1.5">
        {coverage.required_domains.map((domain) => {
          const isMissing = missingSet.has(domain);
          return (
            <span
              key={domain}
              className={`inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium ${
                isMissing
                  ? 'bg-red-100 dark:bg-red-500/20 text-red-800 dark:text-red-200'
                  : 'bg-white/90 dark:bg-slate-900/70 text-emerald-800 dark:text-emerald-200 border border-emerald-200/80 dark:border-emerald-500/30'
              }`}
            >
              {domainBadgeLabel(t, domain)}:{' '}
              {isMissing
                ? t('platformAdmin.statutory.coverage.missing')
                : t('platformAdmin.statutory.coverage.verified')}
            </span>
          );
        })}
      </div>

      {!coverage.pcb_calculator_enabled && (
        <p className="text-xs text-amber-800 dark:text-amber-200">
          {t('platformAdmin.statutory.coverage.pcbGateClosed')}
        </p>
      )}
    </div>
  );
}

function StepUpFields({
  twoFactorEnabled,
  password,
  onPasswordChange,
  totpCode,
  onTotpChange,
}: {
  twoFactorEnabled: boolean;
  password: string;
  onPasswordChange: (val: string) => void;
  totpCode: string;
  onTotpChange: (val: string) => void;
}) {
  const { t } = useTranslation();

  return (
    <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 pt-3 border-t border-gray-100 dark:border-slate-800">
      <FormField label={t('users.confirmWithYourPassword')} required>
        {(aria) => (
          <input
            {...aria}
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => onPasswordChange(e.target.value)}
            placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
            className="form-input"
            required
          />
        )}
      </FormField>
      {twoFactorEnabled && (
        <FormField label={t('auth.twoFactor.title')} required>
          {(aria) => (
            <input
              {...aria}
              type="text"
              inputMode="text"
              autoComplete="one-time-code"
              value={totpCode}
              onChange={(e) => onTotpChange(e.target.value)}
              placeholder="123456" // i18n-ok: OTP numeric example
              className="form-input text-center tracking-widest"
              required
            />
          )}
        </FormField>
      )}
    </div>
  );
}

export function StatutoryRuleSetsSection() {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const twoFactorEnabled = Boolean(user?.two_factor_enabled);

  const [checkDate, setCheckDate] = useState('');
  const [domainFilter, setDomainFilter] = useState<DomainFilter>('all');

  // Clone modal state
  const [cloneSource, setCloneSource] = useState<StatutoryRuleSetSummary | null>(null);
  const [cloneDatasetKey, setCloneDatasetKey] = useState('');
  const [cloneFrom, setCloneFrom] = useState('');
  const [cloneTo, setCloneTo] = useState('');
  const [cloneUrl, setCloneUrl] = useState('');
  const [cloneVersion, setCloneVersion] = useState('');
  const [cloneSha256, setCloneSha256] = useState('');
  const [cloneNotes, setCloneNotes] = useState('');
  const [cloneError, setCloneError] = useState('');

  // Verify modal state
  const [verifyTarget, setVerifyTarget] = useState<StatutoryRuleSetSummary | null>(null);
  const [verifyEffectiveTo, setVerifyEffectiveTo] = useState('');
  const [verifyUrl, setVerifyUrl] = useState('');
  const [verifyVersion, setVerifyVersion] = useState('');
  const [verifySha256, setVerifySha256] = useState('');
  const [verifyNotes, setVerifyNotes] = useState('');
  const [verifyError, setVerifyError] = useState('');

  // Retire modal state
  const [retireTarget, setRetireTarget] = useState<StatutoryRuleSetSummary | null>(null);
  const [retireReason, setRetireReason] = useState('');
  const [retireError, setRetireError] = useState('');

  // PCB Gate modal state
  const [pcbModalOpen, setPcbModalOpen] = useState(false);
  const [pcbTargetEnabled, setPcbTargetEnabled] = useState(false);
  const [pcbNote, setPcbNote] = useState('');
  const [pcbError, setPcbError] = useState('');

  // Shared modal step-up state (only one modal opens at a time)
  const [modalPassword, setModalPassword] = useState('');
  const [modalTotpCode, setModalTotpCode] = useState('');

  const govQuery = useQuery({
    queryKey: ['platform-statutory-rules', checkDate],
    queryFn: () => getStatutoryGovernance(checkDate || undefined),
  });

  const resetStepUp = () => {
    setModalPassword('');
    setModalTotpCode('');
  };

  const invalidateOverview = async () => {
    await queryClient.invalidateQueries({ queryKey: ['platform-statutory-rules'] });
  };

  const openCloneModal = (row: StatutoryRuleSetSummary) => {
    const baseYear = Number(row.effective_from.slice(0, 4)) || new Date().getFullYear();
    const suggestedYear = Math.max(baseYear + 1, 2027);
    const domainSlug = row.rule_code.replace(/_/g, '-');
    setCloneSource(row);
    setCloneDatasetKey(`${domainSlug}-official-${suggestedYear}`);
    setCloneFrom(`${suggestedYear}-01-01`);
    setCloneTo(`${suggestedYear}-12-31`);
    setCloneUrl(row.source_url ?? '');
    setCloneVersion('');
    setCloneSha256('');
    setCloneNotes('');
    setCloneError('');
    resetStepUp();
  };

  const openVerifyModal = (row: StatutoryRuleSetSummary) => {
    const year = row.effective_from.slice(0, 4);
    setVerifyTarget(row);
    setVerifyEffectiveTo(row.effective_to ?? `${year}-12-31`);
    setVerifyUrl(row.source_url ?? '');
    setVerifyVersion(row.source_version ?? '');
    setVerifySha256(row.source_sha256 ?? '');
    setVerifyNotes(row.verification_notes ?? '');
    setVerifyError('');
    resetStepUp();
  };

  const openRetireModal = (row: StatutoryRuleSetSummary) => {
    setRetireTarget(row);
    setRetireReason('');
    setRetireError('');
    resetStepUp();
  };

  const openPcbGateModal = (nextEnabled: boolean) => {
    setPcbTargetEnabled(nextEnabled);
    setPcbNote('');
    setPcbError('');
    resetStepUp();
    setPcbModalOpen(true);
  };

  const cloneMutation = useMutation({
    mutationFn: () => {
      if (!cloneSource) throw new Error('Missing source');
      return cloneStatutoryRuleSet({
        source_rule_set_id: cloneSource.id,
        dataset_key: cloneDatasetKey.trim(),
        effective_from: cloneFrom,
        effective_to: cloneTo,
        ...(cloneUrl.trim() ? { source_url: cloneUrl.trim() } : {}),
        ...(cloneVersion.trim() ? { source_version: cloneVersion.trim() } : {}),
        ...(cloneSha256.trim() ? { source_sha256: cloneSha256.trim() } : {}),
        ...(cloneNotes.trim() ? { verification_notes: cloneNotes.trim() } : {}),
        actor_password: modalPassword,
        ...(twoFactorEnabled && modalTotpCode.trim()
          ? { actor_totp_code: modalTotpCode.trim() }
          : {}),
      });
    },
    onSuccess: async () => {
      setCloneSource(null);
      resetStepUp();
      await invalidateOverview();
      toast.success(t('platformAdmin.statutory.cloneModal.success'));
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('platformAdmin.statutory.cloneModal.failed'));
      setCloneError(msg);
      toast.error(msg);
    },
  });

  const verifyMutation = useMutation({
    mutationFn: () => {
      if (!verifyTarget) throw new Error('Missing target');
      return verifyStatutoryRuleSet(verifyTarget.id, {
        effective_to: verifyEffectiveTo,
        source_url: verifyUrl.trim(),
        source_version: verifyVersion.trim(),
        source_sha256: verifySha256.trim(),
        verification_notes: verifyNotes.trim(),
        actor_password: modalPassword,
        ...(twoFactorEnabled && modalTotpCode.trim()
          ? { actor_totp_code: modalTotpCode.trim() }
          : {}),
      });
    },
    onSuccess: async () => {
      setVerifyTarget(null);
      resetStepUp();
      await invalidateOverview();
      toast.success(t('platformAdmin.statutory.verifyModal.success'));
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('platformAdmin.statutory.verifyModal.failed'));
      setVerifyError(msg);
      toast.error(msg);
    },
  });

  const retireMutation = useMutation({
    mutationFn: () => {
      if (!retireTarget) throw new Error('Missing target');
      return retireStatutoryRuleSet(retireTarget.id, {
        ...(retireReason.trim() ? { reason: retireReason.trim() } : {}),
        actor_password: modalPassword,
        ...(twoFactorEnabled && modalTotpCode.trim()
          ? { actor_totp_code: modalTotpCode.trim() }
          : {}),
      });
    },
    onSuccess: async () => {
      setRetireTarget(null);
      resetStepUp();
      await invalidateOverview();
      toast.success(t('platformAdmin.statutory.retireModal.success'));
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('platformAdmin.statutory.retireModal.failed'));
      setRetireError(msg);
      toast.error(msg);
    },
  });

  const pcbGateMutation = useMutation({
    mutationFn: () =>
      setPcbCalculatorGate({
        enabled: pcbTargetEnabled,
        ...(pcbNote.trim() ? { confirmation_note: pcbNote.trim() } : {}),
        actor_password: modalPassword,
        ...(twoFactorEnabled && modalTotpCode.trim()
          ? { actor_totp_code: modalTotpCode.trim() }
          : {}),
      }),
    onSuccess: async () => {
      setPcbModalOpen(false);
      resetStepUp();
      await invalidateOverview();
      toast.success(t('platformAdmin.statutory.pcbGate.saved'));
    },
    onError: (err: unknown) => {
      const msg = getErrorMessage(err, t('platformAdmin.statutory.pcbGate.failed'));
      setPcbError(msg);
      toast.error(msg);
    },
  });

  const filteredRuleSets = useMemo(() => {
    const list = govQuery.data?.rule_sets ?? [];
    if (domainFilter === 'all') return list;
    return list.filter((rs) => rs.rule_code === domainFilter);
  }, [govQuery.data?.rule_sets, domainFilter]);

  const pcbEnabled = govQuery.data?.pcb_calculator_status === 'enabled';
  const stepUpMissing = !modalPassword || (twoFactorEnabled && !modalTotpCode.trim());

  return (
    <section className="card space-y-5">
      <div className="flex flex-col sm:flex-row sm:items-start sm:justify-between gap-4">
        <div className="flex items-start gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--accent-soft)] flex items-center justify-center shrink-0">
            <Scale className="w-5 h-5 text-[var(--accent-1)]" aria-hidden="true" />
          </div>
          <div>
            <h2 className="text-base font-semibold text-gray-900 dark:text-slate-100">
              {t('platformAdmin.statutory.title')}
            </h2>
            <p className="text-sm text-gray-500 dark:text-slate-400">
              {t('platformAdmin.statutory.subtitle')}
            </p>
          </div>
        </div>

        <div className="flex flex-col sm:flex-row sm:items-end gap-3">
          <div className="w-full sm:w-52">
            <FormField label={t('platformAdmin.statutory.checkDateLabel')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={checkDate}
                  onChange={(e) => setCheckDate(e.target.value)}
                  className="form-input w-full min-w-0"
                />
              )}
            </FormField>
          </div>
          <HelpArticleLink slug="statutory-governance" compact />
        </div>
      </div>

      {govQuery.isLoading ? (
        <div role="status" aria-label={t('common.loading')} className="space-y-4 py-2">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <Skeleton className="h-28 w-full rounded-xl" />
            <Skeleton className="h-28 w-full rounded-xl" />
          </div>
          <Skeleton className="h-44 w-full rounded-xl" />
        </div>
      ) : govQuery.isError || !govQuery.data ? (
        <EmptyState
          compact
          icon={AlertTriangle}
          title={t('platformAdmin.statutory.loadFailed')}
          description={getErrorMessage(govQuery.error, t('common.error'))}
          action={
            <button
              type="button"
              onClick={() => void govQuery.refetch()}
              className="btn-secondary"
            >
              {t('common.retry')}
            </button>
          }
        />
      ) : (
        <div className="space-y-5">
          {/* Coverage readiness cards */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <CoverageCard
              title={t('platformAdmin.statutory.coverage.currentTitle')}
              coverage={govQuery.data.coverage_today}
            />
            <CoverageCard
              title={t('platformAdmin.statutory.coverage.nextYearTitle')}
              coverage={govQuery.data.coverage_next_year}
            />
          </div>

          {/* Automatic PCB gate card */}
          <div className="rounded-xl border border-gray-200 dark:border-slate-800 p-4 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
            <div className="flex items-start gap-3">
              <div
                className={`w-9 h-9 rounded-lg flex items-center justify-center shrink-0 ${
                  pcbEnabled
                    ? 'bg-emerald-50 dark:bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                    : 'bg-amber-50 dark:bg-amber-500/15 text-amber-700 dark:text-amber-300'
                }`}
              >
                {pcbEnabled ? (
                  <ShieldCheck className="w-5 h-5" aria-hidden="true" />
                ) : (
                  <ShieldAlert className="w-5 h-5" aria-hidden="true" />
                )}
              </div>
              <div className="space-y-0.5">
                <div className="flex flex-wrap items-center gap-2">
                  <h3 className="text-sm font-semibold text-gray-900 dark:text-slate-100">
                    {t('platformAdmin.statutory.pcbGate.title')}
                  </h3>
                  <span
                    className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium ${
                      pcbEnabled
                        ? 'bg-emerald-100 dark:bg-emerald-500/20 text-emerald-800 dark:text-emerald-200'
                        : 'bg-amber-100 dark:bg-amber-500/20 text-amber-800 dark:text-amber-200'
                    }`}
                  >
                    {pcbEnabled
                      ? t('platformAdmin.statutory.pcbGate.enabledLabel')
                      : t('platformAdmin.statutory.pcbGate.disabledLabel')}
                  </span>
                </div>
                <p className="text-xs text-gray-500 dark:text-slate-400">
                  {t('platformAdmin.statutory.pcbGate.description')}
                </p>
              </div>
            </div>

            <button
              type="button"
              onClick={() => openPcbGateModal(!pcbEnabled)}
              className={pcbEnabled ? 'btn-secondary shrink-0' : 'btn-primary shrink-0'}
            >
              {pcbEnabled
                ? t('platformAdmin.statutory.pcbGate.disableBtn')
                : t('platformAdmin.statutory.pcbGate.enableBtn')}
            </button>
          </div>

          {/* Domain filter pills */}
          <div className="flex flex-wrap gap-2" role="group" aria-label={t('platformAdmin.statutory.filterLabel')}>
            {DOMAIN_ORDER.map((domain) => {
              const active = domainFilter === domain;
              const label =
                domain === 'all'
                  ? t('platformAdmin.statutory.domains.all')
                  : domainBadgeLabel(t, domain);
              return (
                <button
                  key={domain}
                  type="button"
                  onClick={() => setDomainFilter(domain)}
                  className={`px-3 py-1.5 rounded-lg text-xs font-medium transition-colors ${
                    active
                      ? 'bg-[var(--accent-1)] text-white'
                      : 'bg-gray-100 dark:bg-slate-800 text-gray-700 dark:text-slate-300 hover:bg-gray-200 dark:hover:bg-slate-700'
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </div>

          {/* Rule sets table */}
          {filteredRuleSets.length === 0 ? (
            <EmptyState
              compact
              icon={Scale}
              title={t('platformAdmin.statutory.emptyTitle')}
              description={t('platformAdmin.statutory.emptyDescription')}
            />
          ) : (
            <div className="overflow-x-auto rounded-xl border border-gray-100 dark:border-slate-800">
              <table className="min-w-full divide-y divide-gray-100 dark:divide-slate-800 text-sm">
                <thead className="bg-gray-50/80 dark:bg-slate-800/60 text-xs uppercase text-gray-500 dark:text-slate-400">
                  <tr>
                    <th className="px-3.5 py-2.5 text-left font-semibold">
                      {t('platformAdmin.statutory.cols.datasetKey')}
                    </th>
                    <th className="px-3.5 py-2.5 text-left font-semibold">
                      {t('platformAdmin.statutory.cols.domain')}
                    </th>
                    <th className="px-3.5 py-2.5 text-left font-semibold">
                      {t('platformAdmin.statutory.cols.effectiveWindow')}
                    </th>
                    <th className="px-3.5 py-2.5 text-left font-semibold">
                      {t('platformAdmin.statutory.cols.status')}
                    </th>
                    <th className="px-3.5 py-2.5 text-right font-semibold">
                      {t('platformAdmin.statutory.cols.rows')}
                    </th>
                    <th className="px-3.5 py-2.5 text-left font-semibold">
                      {t('platformAdmin.statutory.cols.provenance')}
                    </th>
                    <th className="px-3.5 py-2.5 text-right font-semibold">
                      {t('common.actions')}
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
                  {filteredRuleSets.map((rs) => {
                    const isLegacy = rs.dataset_key.startsWith('legacy-prototype-');
                    const canVerify = rs.status === 'prototype' && !isLegacy;
                    const canRetire = rs.status !== 'retired';
                    return (
                      <tr key={rs.id} className="hover:bg-gray-50/50 dark:hover:bg-slate-800/30">
                        <td className="px-3.5 py-3 font-mono text-xs text-gray-900 dark:text-slate-100">
                          {rs.dataset_key}
                        </td>
                        <td className="px-3.5 py-3 text-xs font-semibold text-gray-700 dark:text-slate-200">
                          {domainBadgeLabel(t, rs.rule_code)}
                        </td>
                        <td className="px-3.5 py-3 text-xs text-gray-600 dark:text-slate-300 tabular-nums whitespace-nowrap">
                          {rs.effective_from} — {rs.effective_to ?? '—'}
                        </td>
                        <td className="px-3.5 py-3">
                          <StatusBadge status={rs.status} />
                        </td>
                        <td className="px-3.5 py-3 text-right text-xs tabular-nums text-gray-700 dark:text-slate-300">
                          {rs.rule_code === 'pcb'
                            ? t('platformAdmin.statutory.rowWithReliefCount', {
                                rows: rs.row_count,
                                reliefs: rs.relief_count,
                              })
                            : rs.row_count}
                        </td>
                        <td className="px-3.5 py-3 text-xs text-gray-600 dark:text-slate-300 max-w-[14rem] truncate">
                          {rs.source_version ? (
                            <span title={rs.source_sha256 ?? undefined}>
                              {rs.source_version}
                              {rs.source_sha256 ? ` · ${rs.source_sha256.slice(0, 10)}…` : ''}
                            </span>
                          ) : (
                            <span className="text-gray-400 dark:text-slate-500">—</span>
                          )}
                        </td>
                        <td className="px-3.5 py-3 text-right whitespace-nowrap">
                          <div className="inline-flex items-center gap-1.5">
                            <button
                              type="button"
                              onClick={() => openCloneModal(rs)}
                              className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs inline-flex items-center gap-1"
                            >
                              <Copy className="w-3.5 h-3.5" aria-hidden="true" />
                              {t('platformAdmin.statutory.actions.clone')}
                            </button>
                            {canVerify && (
                              <button
                                type="button"
                                onClick={() => openVerifyModal(rs)}
                                className="btn-primary !min-h-8 !py-1 !px-2.5 !text-xs inline-flex items-center gap-1"
                              >
                                <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                                {t('platformAdmin.statutory.actions.verify')}
                              </button>
                            )}
                            {canRetire && (
                              <button
                                type="button"
                                onClick={() => openRetireModal(rs)}
                                className="btn-secondary !min-h-8 !py-1 !px-2.5 !text-xs inline-flex items-center gap-1"
                              >
                                <Archive className="w-3.5 h-3.5" aria-hidden="true" />
                                {t('platformAdmin.statutory.actions.retire')}
                              </button>
                            )}
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      {/* Clone for New Year Modal */}
      <Modal
        open={Boolean(cloneSource)}
        onClose={() => {
          setCloneSource(null);
          resetStepUp();
        }}
        title={t('platformAdmin.statutory.cloneModal.title')}
        maxWidth="max-w-xl"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setCloneError('');
            cloneMutation.mutate();
          }}
          className="space-y-4"
        >
          <p className="text-sm text-gray-600 dark:text-slate-300">
            {t('platformAdmin.statutory.cloneModal.description', {
              source: cloneSource?.dataset_key ?? '',
            })}
          </p>

          {cloneError && (
            <div
              role="alert"
              className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/25"
            >
              {cloneError}
            </div>
          )}

          <FormField label={t('platformAdmin.statutory.fields.datasetKey')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={cloneDatasetKey}
                onChange={(e) => setCloneDatasetKey(e.target.value)}
                className="form-input font-mono"
                required
              />
            )}
          </FormField>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label={t('platformAdmin.statutory.fields.effectiveFrom')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={cloneFrom}
                  onChange={(e) => setCloneFrom(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
            <FormField label={t('platformAdmin.statutory.fields.effectiveTo')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={cloneTo}
                  onChange={(e) => setCloneTo(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label={t('platformAdmin.statutory.fields.sourceUrl')}>
              {(aria) => (
                <input
                  {...aria}
                  type="url"
                  value={cloneUrl}
                  onChange={(e) => setCloneUrl(e.target.value)}
                  placeholder="https://..." // i18n-ok: URL prefix hint
                  className="form-input"
                />
              )}
            </FormField>
            <FormField label={t('platformAdmin.statutory.fields.sourceVersion')}>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={cloneVersion}
                  onChange={(e) => setCloneVersion(e.target.value)}
                  className="form-input"
                />
              )}
            </FormField>
          </div>

          <FormField label={t('platformAdmin.statutory.fields.sourceSha256')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={cloneSha256}
                onChange={(e) => setCloneSha256(e.target.value)}
                className="form-input font-mono text-xs"
              />
            )}
          </FormField>

          <FormField label={t('platformAdmin.statutory.fields.verificationNotes')}>
            {(aria) => (
              <textarea
                {...aria}
                rows={2}
                value={cloneNotes}
                onChange={(e) => setCloneNotes(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>

          <StepUpFields
            twoFactorEnabled={twoFactorEnabled}
            password={modalPassword}
            onPasswordChange={setModalPassword}
            totpCode={modalTotpCode}
            onTotpChange={setModalTotpCode}
          />

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => {
                setCloneSource(null);
                resetStepUp();
              }}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={cloneMutation.isPending || stepUpMissing || !cloneDatasetKey.trim()}
              className="btn-primary inline-flex items-center gap-2"
            >
              {cloneMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('platformAdmin.statutory.cloneModal.submit')}
            </button>
          </div>
        </form>
      </Modal>

      {/* Verify Modal */}
      <Modal
        open={Boolean(verifyTarget)}
        onClose={() => {
          setVerifyTarget(null);
          resetStepUp();
        }}
        title={t('platformAdmin.statutory.verifyModal.title')}
        maxWidth="max-w-xl"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setVerifyError('');
            verifyMutation.mutate();
          }}
          className="space-y-4"
        >
          <p className="text-sm text-gray-600 dark:text-slate-300">
            {t('platformAdmin.statutory.verifyModal.description', {
              dataset: verifyTarget?.dataset_key ?? '',
            })}
          </p>

          {verifyError && (
            <div
              role="alert"
              className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/25"
            >
              {verifyError}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <FormField label={t('platformAdmin.statutory.fields.effectiveTo')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={verifyEffectiveTo}
                  onChange={(e) => setVerifyEffectiveTo(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
            <FormField label={t('platformAdmin.statutory.fields.sourceVersion')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={verifyVersion}
                  onChange={(e) => setVerifyVersion(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
          </div>

          <FormField label={t('platformAdmin.statutory.fields.sourceUrl')} required>
            {(aria) => (
              <input
                {...aria}
                type="url"
                value={verifyUrl}
                onChange={(e) => setVerifyUrl(e.target.value)}
                placeholder="https://..." // i18n-ok: URL prefix hint
                className="form-input"
                required
              />
            )}
          </FormField>

          <FormField label={t('platformAdmin.statutory.fields.sourceSha256')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={verifySha256}
                onChange={(e) => setVerifySha256(e.target.value)}
                className="form-input font-mono text-xs"
                required
              />
            )}
          </FormField>

          <FormField label={t('platformAdmin.statutory.fields.verificationNotes')} required>
            {(aria) => (
              <textarea
                {...aria}
                rows={3}
                value={verifyNotes}
                onChange={(e) => setVerifyNotes(e.target.value)}
                className="form-input"
                required
              />
            )}
          </FormField>

          <StepUpFields
            twoFactorEnabled={twoFactorEnabled}
            password={modalPassword}
            onPasswordChange={setModalPassword}
            totpCode={modalTotpCode}
            onTotpChange={setModalTotpCode}
          />

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => {
                setVerifyTarget(null);
                resetStepUp();
              }}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={
                verifyMutation.isPending ||
                stepUpMissing ||
                !verifyUrl.trim() ||
                !verifyVersion.trim() ||
                !verifySha256.trim() ||
                !verifyNotes.trim()
              }
              className="btn-primary inline-flex items-center gap-2"
            >
              {verifyMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('platformAdmin.statutory.verifyModal.submit')}
            </button>
          </div>
        </form>
      </Modal>

      {/* Retire Modal */}
      <Modal
        open={Boolean(retireTarget)}
        onClose={() => {
          setRetireTarget(null);
          resetStepUp();
        }}
        title={t('platformAdmin.statutory.retireModal.title')}
        maxWidth="max-w-lg"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setRetireError('');
            retireMutation.mutate();
          }}
          className="space-y-4"
        >
          <p className="text-sm text-gray-600 dark:text-slate-300">
            {t('platformAdmin.statutory.retireModal.description', {
              dataset: retireTarget?.dataset_key ?? '',
            })}
          </p>

          {retireError && (
            <div
              role="alert"
              className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/25"
            >
              {retireError}
            </div>
          )}

          <FormField label={t('platformAdmin.statutory.retireModal.reasonLabel')}>
            {(aria) => (
              <textarea
                {...aria}
                rows={2}
                value={retireReason}
                onChange={(e) => setRetireReason(e.target.value)}
                className="form-input"
              />
            )}
          </FormField>

          <StepUpFields
            twoFactorEnabled={twoFactorEnabled}
            password={modalPassword}
            onPasswordChange={setModalPassword}
            totpCode={modalTotpCode}
            onTotpChange={setModalTotpCode}
          />

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => {
                setRetireTarget(null);
                resetStepUp();
              }}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={retireMutation.isPending || stepUpMissing}
              className="btn-primary inline-flex items-center gap-2"
            >
              {retireMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('platformAdmin.statutory.retireModal.submit')}
            </button>
          </div>
        </form>
      </Modal>

      {/* PCB Gate Toggle Modal */}
      <Modal
        open={pcbModalOpen}
        onClose={() => {
          setPcbModalOpen(false);
          resetStepUp();
        }}
        title={
          pcbTargetEnabled
            ? t('platformAdmin.statutory.pcbGate.enableModalTitle')
            : t('platformAdmin.statutory.pcbGate.disableModalTitle')
        }
        maxWidth="max-w-lg"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setPcbError('');
            pcbGateMutation.mutate();
          }}
          className="space-y-4"
        >
          <p className="text-sm text-gray-600 dark:text-slate-300">
            {pcbTargetEnabled
              ? t('platformAdmin.statutory.pcbGate.enableWarning')
              : t('platformAdmin.statutory.pcbGate.disableWarning')}
          </p>

          {pcbError && (
            <div
              role="alert"
              className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/25"
            >
              {pcbError}
            </div>
          )}

          <FormField
            label={t('platformAdmin.statutory.pcbGate.noteLabel')}
            hint={t('platformAdmin.statutory.pcbGate.noteHint')}
            required={pcbTargetEnabled}
          >
            {(aria) => (
              <textarea
                {...aria}
                rows={3}
                value={pcbNote}
                onChange={(e) => setPcbNote(e.target.value)}
                className="form-input"
                required={pcbTargetEnabled}
              />
            )}
          </FormField>

          <StepUpFields
            twoFactorEnabled={twoFactorEnabled}
            password={modalPassword}
            onPasswordChange={setModalPassword}
            totpCode={modalTotpCode}
            onTotpChange={setModalTotpCode}
          />

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => {
                setPcbModalOpen(false);
                resetStepUp();
              }}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={
                pcbGateMutation.isPending ||
                stepUpMissing ||
                (pcbTargetEnabled && pcbNote.trim().length < 10)
              }
              className="btn-primary inline-flex items-center gap-2"
            >
              {pcbGateMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('common.confirm')}
            </button>
          </div>
        </form>
      </Modal>
    </section>
  );
}
