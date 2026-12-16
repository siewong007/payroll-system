import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Eye, EyeOff, Link2 } from 'lucide-react';
import {
  getGoogleAuthorizeUrl,
  getLinkedAccounts,
  getOAuth2Providers,
  unlinkOAuth2Provider,
} from '@/api/oauth2';
import { totpStatus } from '@/api/totp';
import { FormField } from '@/components/ui/FormField';
import { getErrorMessage } from '@/lib/utils';
import { useTurnstileWaiter } from '@/hooks/useTurnstileWaiter';
import { GoogleIcon } from '@/components/ui/GoogleIcon';
import { Modal } from '@/components/ui/Modal';
import { TurnstileWidget } from '@/components/security/TurnstileWidget';

export function LinkedAccounts() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [error, setError] = useState('');
  const [linking, setLinking] = useState(false);
  const [confirmingUnlink, setConfirmingUnlink] = useState(false);
  const [unlinkPassword, setUnlinkPassword] = useState('');
  const [showUnlinkPassword, setShowUnlinkPassword] = useState(false);
  const [unlinkTotpCode, setUnlinkTotpCode] = useState('');
  const [unlinkError, setUnlinkError] = useState('');
  const {
    widgetRef: turnstileRef,
    waitForToken: waitForTurnstileToken,
    handleVerify: handleTurnstileVerify,
    handleExpire: handleTurnstileExpire,
    handleError: handleTurnstileError,
  } = useTurnstileWaiter({
    onVerified: () => {
      setError((prev) =>
        prev === t('auth.verificationSlow') || prev === t('auth.verificationFailed') ? '' : prev,
      );
    },
  });

  const { data: accounts = [], isLoading } = useQuery({
    queryKey: ['oauth2-accounts'],
    queryFn: getLinkedAccounts,
  });
  const { data: providers = [] } = useQuery({
    queryKey: ['oauth2-providers'],
    queryFn: getOAuth2Providers,
    staleTime: 300_000,
  });
  const totpQuery = useQuery({
    queryKey: ['totp-status'],
    queryFn: async () => (await totpStatus()) ?? { enabled: false },
    retry: false,
  });
  const twoFactorEnabled = Boolean(totpQuery.data?.enabled);

  const google = accounts.find((a) => a.provider === 'google');
  const googleEnabled = providers.some((p) => p.provider === 'google' && p.enabled);

  const closeUnlinkModal = () => {
    setConfirmingUnlink(false);
    setUnlinkPassword('');
    setShowUnlinkPassword(false);
    setUnlinkTotpCode('');
    setUnlinkError('');
  };

  const unlink = useMutation({
    mutationFn: ({ provider, password, totpCode }: { provider: string; password: string; totpCode?: string }) =>
      unlinkOAuth2Provider(provider, password, totpCode),
    onSuccess: () => {
      setError('');
      closeUnlinkModal();
      queryClient.invalidateQueries({ queryKey: ['oauth2-accounts'] });
    },
    onError: (err) => setUnlinkError(getErrorMessage(err, t('auth.linkedAccounts.unlinkFailed'))),
  });

  const startLink = async () => {
    if (linking) return;
    setError('');
    setLinking(true);
    try {
      // The /oauth2/link route navigates back to this page on success.
      try {
        sessionStorage.setItem('oauth2_link_return', window.location.pathname + window.location.search);
      } catch {
        // Ignore restricted storage.
      }
      const verification = await waitForTurnstileToken();
      if (verification.kind !== 'verified' && verification.kind !== 'disabled') {
        try {
          sessionStorage.removeItem('oauth2_link_return');
        } catch {
          // Ignore restricted storage.
        }
        setLinking(false);
        if (verification.kind === 'timeout') {
          setError(t('auth.verificationSlow'));
        } else if (verification.kind === 'failed') {
          setError(t('auth.verificationFailed'));
        }
        return;
      }
      window.location.href = await getGoogleAuthorizeUrl(
        'link',
        verification.kind === 'verified' ? verification.token : undefined,
      );
    } catch (err) {
      try {
        sessionStorage.removeItem('oauth2_link_return');
      } catch {
        // Ignore restricted storage.
      }
      setLinking(false);
      setError(getErrorMessage(err, t('auth.googleUnavailable')));
    }
  };

  // Hidden only when there is nothing to do: no provider configured AND
  // nothing linked to manage. A linked row stays visible so it can be unlinked
  // even if the provider is later switched off.
  if (!googleEnabled && !google) {
    return null;
  }

  return (
    <section className="card">
      <div className="section-header">
        <div className="flex items-center gap-2">
          <Link2 className="w-4 h-4 text-gray-400 dark:text-slate-400" />
          <span className="section-title">{t('auth.linkedAccounts.title')}</span>
        </div>
        {google && <span className="badge badge-approved ml-auto">{t('auth.linkedAccounts.linkedBadge')}</span>}
      </div>

      <p className="text-sm text-gray-500 dark:text-slate-400 mb-4">
        {t('auth.linkedAccounts.description')}
      </p>

      {error && (
        <div role="alert" className="mb-4 bg-red-50 dark:bg-red-500/10 border border-red-100 dark:border-red-500/30 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-xl">
          {error}
        </div>
      )}

      <div className="py-4 flex flex-col sm:flex-row sm:items-center gap-3">
        <div className="flex items-center gap-3 min-w-0 flex-1">
          {google?.avatar_url && /^https:\/\//i.test(google.avatar_url) ? (
            <img
              src={google.avatar_url}
              alt=""
              referrerPolicy="no-referrer"
              className="w-8 h-8 rounded-full shrink-0"
            />
          ) : (
            <GoogleIcon />
          )}
          <div className="min-w-0 flex-1">
            <span className="text-sm font-medium text-gray-900 dark:text-slate-100">Google</span>{/* i18n-ok: brand name */}
            <p className="text-xs text-gray-500 dark:text-slate-400 mt-1 truncate">
              {isLoading
                ? t('common.loading')
                : google
                  ? google.provider_email
                    ? t('auth.linkedAccounts.linkedAs', { email: google.provider_email })
                    : t('auth.linkedAccounts.linked')
                  : t('auth.linkedAccounts.notLinked')}
            </p>
          </div>
        </div>
        {google ? (
          <button
            type="button"
            onClick={() => {
              setUnlinkError('');
              setConfirmingUnlink(true);
            }}
            disabled={unlink.isPending}
            className="self-start sm:self-center min-h-11 sm:min-h-9 px-2.5 text-sm font-medium text-red-600 dark:text-red-400 hover:text-red-700 dark:hover:text-red-300 disabled:opacity-50 whitespace-nowrap"
          >
            {unlink.isPending ? t('auth.linkedAccounts.unlinking') : t('auth.linkedAccounts.unlink')}
          </button>
        ) : (
          googleEnabled && (
            <div className="w-full sm:w-[300px] flex flex-col items-start sm:items-end gap-2 max-w-full overflow-hidden">
              <TurnstileWidget
                ref={turnstileRef}
                action="oauth2_google"
                onVerify={handleTurnstileVerify}
                onExpire={handleTurnstileExpire}
                onError={handleTurnstileError}
              />
              <button
                type="button"
                onClick={startLink}
                disabled={linking}
                className="min-h-11 sm:min-h-9 px-2 text-sm font-semibold text-[var(--accent-1)] hover:underline disabled:opacity-50 whitespace-nowrap"
              >
                {t('auth.linkedAccounts.linkAccount')}
              </button>
            </div>
          )
        )}
      </div>

      <Modal
        open={confirmingUnlink}
        onClose={closeUnlinkModal}
        title={t('auth.linkedAccounts.unlinkTitle')}
        maxWidth="max-w-md"
        footer={
          <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
            <button type="button" className="btn-secondary w-full sm:w-auto" onClick={closeUnlinkModal}>
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              form="unlink-google-form"
              disabled={unlink.isPending || !unlinkPassword || (twoFactorEnabled && !unlinkTotpCode.trim())}
              className="btn-danger w-full sm:w-auto"
            >
              {unlink.isPending ? t('auth.linkedAccounts.unlinking') : t('auth.linkedAccounts.unlinkSubmit')}
            </button>
          </div>
        }
      >
        <form
          id="unlink-google-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (!unlinkPassword || (twoFactorEnabled && !unlinkTotpCode.trim())) return;
            setUnlinkError('');
            unlink.mutate({
              provider: 'google',
              password: unlinkPassword,
              ...(twoFactorEnabled && unlinkTotpCode.trim() ? { totpCode: unlinkTotpCode.trim() } : {}),
            });
          }}
          className="space-y-4"
        >
          {unlinkError && (
            <div role="alert" className="bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 text-red-700 dark:text-red-300 text-sm px-3.5 py-2.5 rounded-lg">
              {unlinkError}
            </div>
          )}
          <p className="text-sm text-[var(--muted-foreground)]">
            {t('auth.linkedAccounts.unlinkBody')}
          </p>
          <FormField label={t('auth.twoFactor.confirmPasswordPrompt')} required>
            {(aria) => (
              <div className="relative">
                <input
                  {...aria}
                  type={showUnlinkPassword ? 'text' : 'password'}
                  autoComplete="current-password"
                  value={unlinkPassword}
                  onChange={(e) => setUnlinkPassword(e.target.value)}
                  placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                  className="form-input pr-11"
                  required
                />
                <button
                  type="button"
                  onClick={() => setShowUnlinkPassword((v) => !v)}
                  aria-label={showUnlinkPassword ? t('a11y.hidePassword') : t('a11y.showPassword')}
                  aria-pressed={showUnlinkPassword}
                  className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
                >
                  {showUnlinkPassword ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
                </button>
              </div>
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
                  autoCapitalize="none"
                  spellCheck={false}
                  value={unlinkTotpCode}
                  onChange={(e) => setUnlinkTotpCode(e.target.value)}
                  placeholder="123456"
                  className="form-input text-center tracking-widest"
                  required
                />
              )}
            </FormField>
          )}
        </form>
      </Modal>
    </section>
  );
}
