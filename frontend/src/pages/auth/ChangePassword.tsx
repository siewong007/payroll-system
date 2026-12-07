import { useState } from 'react';
import { Navigate, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { Eye, EyeOff, Loader2, LogOut } from 'lucide-react';
import { useAuth } from '@/context/AuthContext';
import api from '@/api/client';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { Skeleton } from '@/components/ui/Skeleton';
import { AuthLayout } from '@/components/layout/AuthLayout';
import { PASSWORD_MAX_BYTES, PASSWORD_MIN_LENGTH, passwordPolicyHint, validatePassword } from '@/lib/password';
import { toast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

export function ChangePassword() {
  const { user, logout, isAuthenticated, isLoading } = useAuth();
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [currentPassword, setCurrentPassword] = useState('');
  const [newPassword, setNewPassword] = useState('');
  const [confirmPassword, setConfirmPassword] = useState('');
  const [totpCode, setTotpCode] = useState('');
  const requiresTotp = Boolean(user?.two_factor_enabled);
  const [showCurrent, setShowCurrent] = useState(false);
  const [showNew, setShowNew] = useState(false);
  const [showConfirm, setShowConfirm] = useState(false);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);

  if (isLoading) {
    return (
      <AuthLayout>
        <div
          role="status"
          aria-label={t('common.loading')}
          className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7 space-y-5"
        >
          <BrandLogo variant="lockup-auto" priority className="h-10 w-auto mx-auto rounded-lg" />
          <div className="space-y-3 py-2">
            <Skeleton className="h-4 w-44 mx-auto" />
            <Skeleton className="h-11 w-full rounded-lg" />
            <Skeleton className="h-11 w-full rounded-lg" />
            <Skeleton className="h-11 w-full rounded-lg" />
          </div>
        </div>
      </AuthLayout>
    );
  }

  if (!isAuthenticated) {
    return <Navigate to="/login" replace />;
  }

  const handleSignOut = async () => {
    await logout();
    navigate('/login', { replace: true });
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError('');

    if (newPassword !== confirmPassword) {
      setError(t('auth.change.mismatch'));
      return;
    }

    const policyError = validatePassword(newPassword);
    if (policyError) {
      setError(policyError);
      return;
    }

    if (requiresTotp && !totpCode.trim()) {
      setError(t('auth.change.totpRequired'));
      return;
    }

    setLoading(true);
    try {
      await api.put('/auth/change-password', {
        current_password: currentPassword,
        new_password: newPassword,
        ...(requiresTotp && totpCode.trim() ? { totp_code: totpCode.trim() } : {}),
      });

      // Logout so user logs in with new password (token is already revoked server-side)
      await logout({ skipRemotePushDelete: true });
      toast.success(t('auth.change.success'));
      navigate('/login');
    } catch (err: unknown) {
      setError(getErrorMessage(err, t('auth.change.failed')));
    } finally {
      setLoading(false);
    }
  };

  return (
    <AuthLayout
      footerExtra={
        <div className="pb-2">
          <button
            type="button"
            onClick={() => void handleSignOut()}
            className="inline-flex min-h-11 items-center justify-center gap-1.5 rounded-lg px-4 text-sm font-medium text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] transition-colors"
          >
            <LogOut className="w-4 h-4" aria-hidden="true" />
            {t('nav.signOut')}
          </button>
        </div>
      }
    >
      <div className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7">
        <div className="text-center mb-5">
          <BrandLogo variant="lockup-auto" priority className="h-10 w-auto mx-auto mb-3 rounded-lg" />
          <h1 className="text-xl font-semibold text-[var(--foreground)]">{t('auth.change.title')}</h1>
          <p className="text-sm text-[var(--muted-foreground)] mt-1">
            {t('auth.change.body')}
          </p>
        </div>

        {error && (
          <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-200 dark:border-red-500/30 mb-4">
            {error}
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label className="form-label" htmlFor="cpw-current">{t('auth.change.current')}</label>
            <div className="relative">
              <input
                id="cpw-current"
                type={showCurrent ? 'text' : 'password'}
                value={currentPassword}
                onChange={(e) => setCurrentPassword(e.target.value)}
                className="form-input pr-11"
                autoComplete="current-password"
                required
                placeholder={t('auth.change.currentPlaceholder')}
              />
              <button
                type="button"
                onClick={() => setShowCurrent((v) => !v)}
                aria-label={showCurrent ? t('a11y.hidePassword') : t('a11y.showPassword')}
                aria-pressed={showCurrent}
                className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
              >
                {showCurrent ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
              </button>
            </div>
          </div>
          <div>
            <label className="form-label" htmlFor="cpw-new">{t('auth.change.new')}</label>
            <div className="relative">
              <input
                id="cpw-new"
                type={showNew ? 'text' : 'password'}
                value={newPassword}
                onChange={(e) => setNewPassword(e.target.value)}
                className="form-input pr-11"
                autoComplete="new-password"
                required
                minLength={PASSWORD_MIN_LENGTH}
                maxLength={PASSWORD_MAX_BYTES}
                placeholder={t('auth.change.newPlaceholder')}
              />
              <button
                type="button"
                onClick={() => setShowNew((v) => !v)}
                aria-label={showNew ? t('a11y.hidePassword') : t('a11y.showPassword')}
                aria-pressed={showNew}
                className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
              >
                {showNew ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
              </button>
            </div>
            <p className="text-xs text-[var(--muted-foreground)] mt-1">{passwordPolicyHint()}</p>
          </div>
          <div>
            <label className="form-label" htmlFor="cpw-confirm">{t('auth.change.confirm')}</label>
            <div className="relative">
              <input
                id="cpw-confirm"
                type={showConfirm ? 'text' : 'password'}
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                className="form-input pr-11"
                autoComplete="new-password"
                required
                placeholder={t('auth.change.confirmPlaceholder')}
              />
              <button
                type="button"
                onClick={() => setShowConfirm((v) => !v)}
                aria-label={showConfirm ? t('a11y.hidePassword') : t('a11y.showPassword')}
                aria-pressed={showConfirm}
                className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
              >
                {showConfirm ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
              </button>
            </div>
          </div>
          {requiresTotp && (
            <div>
              <label className="form-label" htmlFor="cpw-totp">
                {t('auth.change.totpCode')}
              </label>
              <input
                id="cpw-totp"
                type="text"
                inputMode="numeric"
                autoComplete="one-time-code"
                value={totpCode}
                onChange={(e) => setTotpCode(e.target.value)}
                required
                placeholder={t('auth.change.totpPlaceholder')}
                className="form-input tabular-nums"
              />
            </div>
          )}
          <button
            type="submit"
            disabled={loading}
            className="btn-primary w-full inline-flex items-center justify-center gap-2"
          >
            {loading ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                {t('auth.change.submitting')}
              </>
            ) : (
              t('auth.change.submit')
            )}
          </button>
        </form>
      </div>
    </AuthLayout>
  );
}
