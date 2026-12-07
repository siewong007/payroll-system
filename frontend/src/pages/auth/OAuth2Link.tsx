import { useEffect, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { Eye, EyeOff, Loader2, X } from 'lucide-react';
import { useAuth } from '@/context/AuthContext';
import { linkGoogleAccount } from '@/api/oauth2';
import { createSingleReadUrlParams } from '@/lib/oauthParams';
import { getErrorMessage, safeRedirectPath } from '@/lib/utils';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { AuthLayout } from '@/components/layout/AuthLayout';

const RETURN_PATH_KEY = 'oauth2_link_return';

const linkUrlParams = createSingleReadUrlParams('search');

function readReturnPath(): string | null {
  try {
    return safeRedirectPath(sessionStorage.getItem(RETURN_PATH_KEY));
  } catch {
    return null;
  }
}

function clearReturnPath() {
  try {
    sessionStorage.removeItem(RETURN_PATH_KEY);
  } catch {
    // Ignore storage errors in restricted environments.
  }
}

export function OAuth2Link() {
  const navigate = useNavigate();
  const { t } = useTranslation();
  const { user, isAuthenticated, isLoading } = useAuth();
  const [error, setError] = useState('');
  const [pendingLink, setPendingLink] = useState<{ code: string; state: string } | null>(null);
  const [password, setPassword] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [totpCode, setTotpCode] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const twoFactorEnabled = Boolean(user?.two_factor_enabled);

  // Where the LinkedAccounts card sat before the round-trip to Google.
  const returnTo = readReturnPath();

  useEffect(() => {
    // The page reload wiped the in-memory token; linking needs the session
    // the refresh restores, so nothing may proceed while it is still in flight.
    if (isLoading) {
      return;
    }

    const params = linkUrlParams.take();

    const providerError = params.get('error');
    if (providerError) {
      linkUrlParams.clear();
      setError(
        providerError === 'access_denied'
          ? t('auth.oauthLink.cancelled')
          : t('auth.oauthLink.failed'),
      );
      return;
    }

    if (!isAuthenticated) {
      linkUrlParams.clear();
      setError(t('auth.oauthLink.sessionLost'));
      return;
    }

    const code = params.get('code');
    const state = params.get('state');
    if (!code || !state) {
      linkUrlParams.clear();
      setError(t('auth.oauthLink.missingData'));
      return;
    }

    setPendingLink({ code, state });
  }, [isLoading, isAuthenticated, t]);

  const handleConfirm = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pendingLink || !password || (twoFactorEnabled && !totpCode.trim())) {
      return;
    }
    setError('');
    setSubmitting(true);
    try {
      await linkGoogleAccount(
        pendingLink.code,
        pendingLink.state,
        password,
        ...(twoFactorEnabled && totpCode.trim() ? [totpCode.trim()] : []),
      );
      linkUrlParams.clear();
      clearReturnPath();
      navigate(user?.must_change_password ? '/change-password' : (returnTo ?? '/'), { replace: true });
    } catch (err: unknown) {
      setError(getErrorMessage(err, t('auth.oauthLink.linkFailed')));
    } finally {
      setSubmitting(false);
    }
  };

  if (pendingLink) {
    return (
      <AuthLayout>
        <div className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7 space-y-5">
          <div className="text-center space-y-2">
            <BrandLogo variant="lockup-auto" className="h-10 w-auto mx-auto rounded-lg" />
            <h1 className="text-lg font-semibold text-[var(--foreground)]">
              {t('auth.oauthLink.confirmTitle')}
            </h1>
            <p className="text-sm text-[var(--muted-foreground)]">
              {t('auth.oauthLink.confirmPrompt')}
            </p>
          </div>

          <form onSubmit={handleConfirm} className="space-y-4">
            {error && (
              <div role="alert" className="bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 text-red-700 dark:text-red-300 text-sm px-3.5 py-2.5 rounded-lg">
                {error}
              </div>
            )}

            <div>
              <label className="form-label" htmlFor="oauth-link-password">
                {t('auth.twoFactor.confirmPasswordPrompt')}
              </label>
              <div className="relative">
                <input
                  id="oauth-link-password"
                  type={showPassword ? 'text' : 'password'}
                  autoComplete="current-password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                  className="form-input pr-11"
                  required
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
            </div>

            {twoFactorEnabled && (
              <div>
                <label className="form-label" htmlFor="oauth-link-totp">
                  {t('auth.twoFactor.title')}
                </label>
                <input
                  id="oauth-link-totp"
                  type="text"
                  inputMode="text"
                  autoComplete="one-time-code"
                  autoCapitalize="none"
                  spellCheck={false}
                  value={totpCode}
                  onChange={(e) => setTotpCode(e.target.value)}
                  placeholder="123456"
                  className="form-input text-center tracking-widest"
                  required
                />
              </div>
            )}

            <button
              type="submit"
              disabled={submitting || !password || (twoFactorEnabled && !totpCode.trim())}
              className="btn-primary w-full inline-flex items-center justify-center gap-2"
            >
              {submitting ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  {t('auth.twoFactor.confirming')}
                </>
              ) : (
                t('auth.oauthLink.confirmAction')
              )}
            </button>

            <div className="text-center">
              <Link
                to={returnTo ?? '/'}
                onClick={() => {
                  linkUrlParams.clear();
                  clearReturnPath();
                }}
                className="btn-secondary w-full"
              >
                {t('common.cancel')}
              </Link>
            </div>
          </form>
        </div>
      </AuthLayout>
    );
  }

  if (error) {
    return (
      <AuthLayout>
        <div role="alert" className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7 text-center space-y-4">
          <div className="w-12 h-12 bg-red-50 dark:bg-red-500/15 border border-red-200 dark:border-red-500/30 rounded-lg flex items-center justify-center mx-auto">
            <X className="w-6 h-6 text-red-600 dark:text-red-400" aria-hidden="true" />
          </div>
          <p className="text-sm text-[var(--muted-foreground)]">{error}</p>
          <Link
            to={returnTo ?? '/'}
            onClick={() => {
              linkUrlParams.clear();
              clearReturnPath();
            }}
            className="btn-primary w-full"
          >
            {t('common.goBack')}
          </Link>
        </div>
      </AuthLayout>
    );
  }

  return (
    <AuthLayout>
      <div
        role="status"
        className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7 text-center space-y-4"
      >
        <BrandLogo variant="lockup-auto" className="h-10 w-auto mx-auto rounded-lg" />
        <div className="py-2 flex justify-center">
          <Loader2 className="w-7 h-7 animate-spin text-[var(--accent-1)]" aria-hidden="true" />
        </div>
        <p className="text-sm text-[var(--muted-foreground)]">{t('auth.oauthLink.linking')}</p>
      </div>
    </AuthLayout>
  );
}
