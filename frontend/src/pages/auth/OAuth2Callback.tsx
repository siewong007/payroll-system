import { useCallback, useEffect, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { Loader2, X } from 'lucide-react';
import api from '@/api/client';
import { useAuth } from '@/context/AuthContext';
import { createSingleReadUrlParams } from '@/lib/oauthParams';
import { hasOnlyEmployeeRole } from '@/lib/roles';
import { safeRedirectPath, translateServerMessage } from '@/lib/utils';
import { TwoFactorPrompt } from '@/components/security/TwoFactorPrompt';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { AuthLayout } from '@/components/layout/AuthLayout';
import type { LoginResponse, User } from '@/types';

const callbackUrlParams = createSingleReadUrlParams('hash');
let inflightRefresh: Promise<LoginResponse> | null = null;

function consumeOAuth2Redirect(): string | null {
  try {
    const target = safeRedirectPath(sessionStorage.getItem('oauth2_login_redirect'));
    sessionStorage.removeItem('oauth2_login_redirect');
    return target;
  } catch {
    return null;
  }
}

export function OAuth2Callback() {
  const navigate = useNavigate();
  const { t } = useTranslation();
  const { user, isLoading, setSession } = useAuth();
  const [error, setError] = useState('');
  const [mfaToken, setMfaToken] = useState<string | null>(null);

  const goPostLogin = useCallback(
    (loggedInUser: User) => {
      const storedRedirect = consumeOAuth2Redirect();
      if (loggedInUser.must_change_password) {
        navigate('/change-password', { replace: true });
        return;
      }
      navigate(storedRedirect ?? (hasOnlyEmployeeRole(loggedInUser) ? '/portal' : '/'), { replace: true });
    },
    [navigate],
  );

  useEffect(() => {
    const params = callbackUrlParams.take();

    const status = params.get('status');
    const pendingMfaToken = params.get('mfa_token');
    // The backend redirects here with a human-readable reason when the exchange
    // fails, rather than leaving the browser on a raw JSON error body.
    const serverError = params.get('error');

    if (serverError) {
      setError(translateServerMessage(serverError));
      return;
    }

    if (pendingMfaToken) {
      setMfaToken(pendingMfaToken);
      return;
    }

    if (status !== 'ok') {
      setError(t('auth.oauth.missingData'));
      return;
    }

    if (isLoading) {
      return;
    }

    if (user) {
      callbackUrlParams.clear();
      goPostLogin(user);
      return;
    }

    let cancelled = false;
    const promise =
      inflightRefresh ??
      api.post<LoginResponse>('/auth/refresh', {}).then((res) => res.data);
    inflightRefresh = promise;

    promise
      .then((data) => {
        inflightRefresh = null;
        callbackUrlParams.clear();
        if (cancelled) return;
        setSession(data.token, data.user);
        goPostLogin(data.user);
      })
      .catch(() => {
        inflightRefresh = null;
        callbackUrlParams.clear();
        if (!cancelled) {
          setError(t('auth.oauth.processFailed'));
        }
      });

    return () => {
      cancelled = true;
    };
  }, [goPostLogin, isLoading, setSession, t, user]);

  if (error) {
    return (
      <AuthLayout>
        <div role="alert" className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7 text-center space-y-4">
          <div className="w-12 h-12 bg-red-50 dark:bg-red-500/15 border border-red-200 dark:border-red-500/30 rounded-lg flex items-center justify-center mx-auto">
            <X className="w-6 h-6 text-red-600 dark:text-red-400" aria-hidden="true" />
          </div>
          <p className="text-sm text-[var(--muted-foreground)]">{error}</p>
          <Link
            to="/login"
            onClick={() => {
              callbackUrlParams.clear();
            }}
            className="btn-primary w-full"
          >
            {t('auth.backToLogin')}
          </Link>
        </div>
      </AuthLayout>
    );
  }

  if (mfaToken) {
    return (
      <AuthLayout>
        <div className="bg-[var(--card)] festive-surface border border-[var(--border)] rounded-xl shadow-sm p-4 sm:p-7">
          <div className="text-center mb-6">
            <BrandLogo variant="lockup-auto" className="h-10 w-auto mx-auto mb-3 rounded-lg" />
          </div>
          <TwoFactorPrompt
            mfaToken={mfaToken}
            onSuccess={(u) => {
              callbackUrlParams.clear();
              goPostLogin(u);
            }}
            onBack={() => {
              callbackUrlParams.clear();
              navigate('/login', { replace: true });
            }}
          />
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
        <p className="text-sm text-[var(--muted-foreground)]">{t('auth.oauth.completing')}</p>
      </div>
    </AuthLayout>
  );
}
