import { useContext, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { ShieldCheck, ShieldOff, Copy, Download, Check, Eye, EyeOff } from 'lucide-react';
import {
  totpStatus,
  totpSetupBegin,
  totpSetupConfirm,
  totpDisable,
  totpRegenerateBackupCodes,
} from '@/api/totp';
import { AuthContext } from '@/context/AuthContext';
import { FormField } from '@/components/ui/FormField';
import { triggerBlobDownload } from '@/lib/download';
import { getErrorMessage } from '@/lib/utils';

type View = 'idle' | 'setting_up' | 'backup_codes' | 'disabling' | 'regenerating';

export function TwoFactorSetup() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const auth = useContext(AuthContext);
  const [view, setView] = useState<View>('idle');
  const [confirmCode, setConfirmCode] = useState('');
  const [password, setPassword] = useState('');
  const [stepUpCode, setStepUpCode] = useState('');
  const [backupCodes, setBackupCodes] = useState<string[]>([]);
  const [error, setError] = useState('');
  const [success, setSuccess] = useState('');
  const [copied, setCopied] = useState(false);
  const [copiedSecret, setCopiedSecret] = useState(false);
  const [showPassword, setShowPassword] = useState(false);

  const { data: status, isLoading } = useQuery({
    queryKey: ['totp-status'],
    queryFn: totpStatus,
  });

  const beginMutation = useMutation({
    mutationFn: totpSetupBegin,
    onSuccess: () => {
      setError('');
      setView('setting_up');
    },
    onError: (err: unknown) => setError(getErrorMessage(err, t('auth.twoFactor.setupFailed'))),
  });

  const confirmMutation = useMutation({
    mutationFn: ({ code, pw }: { code: string; pw: string }) => totpSetupConfirm(code, pw),
    onSuccess: (data) => {
      setError('');
      setBackupCodes(data.backup_codes);
      setView('backup_codes');
      setConfirmCode('');
      setPassword('');
      if (auth?.user && auth.token) {
        auth.setSession(auth.token, { ...auth.user, two_factor_enabled: true });
      }
      queryClient.invalidateQueries({ queryKey: ['totp-status'] });
      queryClient.invalidateQueries({ queryKey: ['sessions'] });
    },
    onError: (err: unknown) => setError(getErrorMessage(err, t('auth.twoFactor.invalidCode'))),
  });

  const disableMutation = useMutation({
    mutationFn: ({ pw, code }: { pw: string; code: string }) => totpDisable(pw, code),
    onSuccess: () => {
      setError('');
      setPassword('');
      setStepUpCode('');
      setView('idle');
      setSuccess(t('auth.twoFactor.disabled'));
      setTimeout(() => setSuccess(''), 3000);
      if (auth?.user && auth.token) {
        auth.setSession(auth.token, { ...auth.user, two_factor_enabled: false });
      }
      queryClient.invalidateQueries({ queryKey: ['totp-status'] });
      queryClient.invalidateQueries({ queryKey: ['sessions'] });
    },
    onError: (err: unknown) => setError(getErrorMessage(err, t('auth.twoFactor.disableFailed'))),
  });

  const regenerateMutation = useMutation({
    mutationFn: ({ pw, code }: { pw: string; code: string }) => totpRegenerateBackupCodes(pw, code),
    onSuccess: (data) => {
      setError('');
      setPassword('');
      setStepUpCode('');
      setBackupCodes(data.backup_codes);
      setView('backup_codes');
    },
    onError: (err: unknown) => setError(getErrorMessage(err, t('auth.twoFactor.regenFailed'))),
  });

  const handleCopyBackupCodes = async () => {
    try {
      await navigator.clipboard.writeText(backupCodes.join('\n'));
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  };

  const handleDownloadBackupCodes = () => {
    triggerBlobDownload(backupCodes.join('\n') + '\n', 'payrollmy-backup-codes.txt', 'text/plain');
  };

  if (isLoading) {
    return (
      <div className="card">
        <div className="flex justify-center py-8">
          <div className="animate-spin rounded-full h-6 w-6 border-b-2 border-[var(--foreground)]" />
        </div>
      </div>
    );
  }

  return (
    <div className="card">
      <div className="section-header">
        <div className="flex items-center gap-2">
          <ShieldCheck className="w-4 h-4 text-[var(--muted-foreground)]" />
          <span className="section-title">{t('auth.twoFactor.setupTitle')}</span>
        </div>
        {status?.enabled ? (
          <span className="badge badge-approved ml-auto">{t('auth.twoFactor.enabledBadge')}</span>
        ) : (
          <span className="badge badge-cancelled ml-auto">{t('auth.twoFactor.offBadge')}</span>
        )}
      </div>

      <p className="text-sm text-[var(--muted-foreground)] mb-4">
        {t('auth.twoFactor.description')}
      </p>

      {error && (
        <div role="alert" className="bg-red-50 dark:bg-red-500/10 border border-red-100 dark:border-red-500/30 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-xl mb-4">
          {error}
        </div>
      )}
      {success && (
        <div role="status" className="bg-green-50 dark:bg-emerald-500/10 border border-green-100 dark:border-emerald-500/30 text-green-600 dark:text-emerald-300 text-sm px-4 py-3 rounded-xl mb-4">
          {success}
        </div>
      )}

      {view === 'backup_codes' && (
        <div className="space-y-4">
          <div className="bg-amber-50 dark:bg-amber-500/15 border border-amber-200/70 dark:border-amber-500/30 text-amber-800 dark:text-amber-200 text-sm px-4 py-3 rounded-xl">
            {t('auth.twoFactor.backupWarning')}
          </div>
          <div className="grid grid-cols-2 gap-2 p-4 bg-[var(--surface-subtle)] text-[var(--foreground)] border border-[var(--border)] rounded-lg font-mono text-xs sm:text-sm">
            {backupCodes.map((code) => (
              <div key={code} className="break-all">{code}</div>
            ))}
          </div>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={handleCopyBackupCodes}
              className="btn-secondary flex-1 sm:flex-initial"
            >
              {copied ? <Check className="w-4 h-4" /> : <Copy className="w-4 h-4" />}
              {copied ? t('auth.twoFactor.copied') : t('auth.twoFactor.copy')}
            </button>
            <button
              type="button"
              onClick={handleDownloadBackupCodes}
              className="btn-secondary flex-1 sm:flex-initial"
            >
              <Download className="w-4 h-4" />
              {t('auth.twoFactor.download')}
            </button>
          </div>
          <button
            type="button"
            onClick={() => {
              setBackupCodes([]);
              setView('idle');
            }}
            className="btn-primary w-full"
          >
            {t('auth.twoFactor.savedCodes')}
          </button>
        </div>
      )}

      {view === 'setting_up' && beginMutation.data && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (!confirmCode.trim() || !password || confirmMutation.isPending) return;
            confirmMutation.mutate({ code: confirmCode.trim(), pw: password });
          }}
          className="space-y-4"
        >
          <div className="flex justify-center">
            <img
              src={`data:image/png;base64,${beginMutation.data.qr_code_base64}`}
              alt={t('auth.twoFactor.qrAlt')}
              className="rounded-xl border border-[var(--border)] bg-white p-1"
              width={200}
              height={200}
            />
          </div>
          <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] p-3 text-center space-y-2">
            <p className="text-xs text-[var(--muted-foreground)]">
              {t('auth.twoFactor.manualEntry')}
            </p>
            <p className="font-mono text-xs text-[var(--foreground)] break-all select-all">
              {beginMutation.data.secret}
            </p>
            <button
              type="button"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(beginMutation.data.secret);
                  setCopiedSecret(true);
                  window.setTimeout(() => setCopiedSecret(false), 2000);
                } catch {
                  setCopiedSecret(false);
                }
              }}
              className="btn-secondary min-h-11 sm:min-h-8 w-full sm:w-auto text-xs"
            >
              {copiedSecret ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
              {copiedSecret ? t('auth.twoFactor.copied') : t('auth.twoFactor.copy')}
            </button>
          </div>
          <FormField label={t('auth.twoFactor.confirmLabel')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                inputMode="numeric"
                autoComplete="one-time-code"
                value={confirmCode}
                onChange={(e) => setConfirmCode(e.target.value)}
                className="form-input text-center tracking-widest"
                placeholder="123456"
              />
            )}
          </FormField>
          <FormField label={t('auth.twoFactor.confirmPasswordPrompt')}>
            {(aria) => (
              <div className="relative">
                <input
                  {...aria}
                  type={showPassword ? 'text' : 'password'}
                  autoComplete="current-password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  className="form-input pr-11"
                  placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                />
                <button
                  type="button"
                  onClick={() => setShowPassword((v) => !v)}
                  aria-label={showPassword ? t('a11y.hidePassword') : t('a11y.showPassword')}
                  aria-pressed={showPassword}
                  className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
                >
                  {showPassword ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
                </button>
              </div>
            )}
          </FormField>
          <div className="flex flex-col-reverse sm:flex-row gap-2">
            <button
              type="button"
              onClick={() => {
                setView('idle');
                setConfirmCode('');
                setPassword('');
                setShowPassword(false);
                setError('');
              }}
              className="btn-secondary w-full sm:w-auto"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={!confirmCode.trim() || !password || confirmMutation.isPending}
              className="btn-primary flex-1"
            >
              {confirmMutation.isPending ? t('auth.twoFactor.verifying') : t('auth.twoFactor.confirmEnable')}
            </button>
          </div>
        </form>
      )}

      {(view === 'disabling' || view === 'regenerating') && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (!password || !stepUpCode.trim() || disableMutation.isPending || regenerateMutation.isPending) return;
            if (view === 'disabling') {
              disableMutation.mutate({ pw: password, code: stepUpCode.trim() });
            } else {
              regenerateMutation.mutate({ pw: password, code: stepUpCode.trim() });
            }
          }}
          className="space-y-3"
        >
          <FormField label={t('auth.twoFactor.confirmPasswordPrompt')}>
            {(aria) => (
              <div className="relative">
                <input
                  {...aria}
                  type={showPassword ? 'text' : 'password'}
                  autoComplete="current-password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  className="form-input pr-11"
                  placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                />
                <button
                  type="button"
                  onClick={() => setShowPassword((v) => !v)}
                  aria-label={showPassword ? t('a11y.hidePassword') : t('a11y.showPassword')}
                  aria-pressed={showPassword}
                  className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
                >
                  {showPassword ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
                </button>
              </div>
            )}
          </FormField>
          <FormField label={t('auth.twoFactor.title')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                inputMode="text"
                autoComplete="one-time-code"
                autoCapitalize="none"
                spellCheck={false}
                value={stepUpCode}
                onChange={(e) => setStepUpCode(e.target.value)}
                className="form-input text-center tracking-widest"
                placeholder="123456"
              />
            )}
          </FormField>
          <div className="flex flex-col-reverse sm:flex-row gap-2">
            <button
              type="button"
              onClick={() => {
                setView('idle');
                setPassword('');
                setShowPassword(false);
                setStepUpCode('');
                setError('');
              }}
              className="btn-secondary w-full sm:w-auto"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={!password || !stepUpCode.trim() || disableMutation.isPending || regenerateMutation.isPending}
              className={view === 'disabling' ? 'btn-danger flex-1' : 'btn-primary flex-1'}
            >
              {disableMutation.isPending || regenerateMutation.isPending ? t('auth.twoFactor.confirming') : t('auth.twoFactor.confirm')}
            </button>
          </div>
        </form>
      )}

      {view === 'idle' && (
        <>
          {status?.enabled ? (
            <div className="space-y-3">
              <div className="flex items-center gap-2 text-sm text-green-700 dark:text-emerald-300 bg-green-50 dark:bg-emerald-500/10 border border-green-100 dark:border-emerald-500/30 px-4 py-3 rounded-xl">
                <ShieldCheck className="w-4 h-4 shrink-0" />
                {t('auth.twoFactor.enabledBanner')}
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={() => setView('regenerating')}
                  className="btn-secondary flex-1 sm:flex-initial"
                >
                  {t('auth.twoFactor.regenerate')}
                </button>
                <button
                  type="button"
                  onClick={() => setView('disabling')}
                  className="btn-secondary flex-1 sm:flex-initial text-red-600 dark:text-red-400"
                >
                  <ShieldOff className="w-4 h-4" />
                  {t('auth.twoFactor.disable')}
                </button>
              </div>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => beginMutation.mutate()}
              disabled={beginMutation.isPending}
              className="min-h-11 inline-flex items-center gap-2 text-sm font-semibold text-[var(--accent-1)] hover:opacity-80 transition-opacity"
            >
              <ShieldCheck className="w-4 h-4" />
              {beginMutation.isPending ? t('auth.twoFactor.starting') : t('auth.twoFactor.enable')}
            </button>
          )}
        </>
      )}
    </div>
  );
}
