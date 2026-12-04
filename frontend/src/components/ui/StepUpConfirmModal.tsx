import { useEffect, useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Eye, EyeOff, Loader2 } from 'lucide-react';
import { useAuth } from '@/context/AuthContext';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import type { StepUpCredentials } from '@/types';

interface StepUpConfirmModalProps {
  open: boolean;
  title: string;
  description?: ReactNode;
  confirmLabel: string;
  pendingLabel?: string;
  variant?: 'primary' | 'danger';
  pending?: boolean;
  error?: string;
  onClose: () => void;
  onConfirm: (credentials: StepUpCredentials) => void;
}

export function StepUpConfirmModal({
  open,
  title,
  description,
  confirmLabel,
  pendingLabel,
  variant = 'primary',
  pending = false,
  error,
  onClose,
  onConfirm,
}: StepUpConfirmModalProps) {
  const { t } = useTranslation();
  const { user } = useAuth();
  const twoFactorEnabled = Boolean(user?.two_factor_enabled);
  const [password, setPassword] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [totpCode, setTotpCode] = useState('');
  const formId = useId();

  useEffect(() => {
    if (!open) {
      setPassword('');
      setShowPassword(false);
      setTotpCode('');
    }
  }, [open]);

  const canSubmit = Boolean(password) && (!twoFactorEnabled || Boolean(totpCode.trim())) && !pending;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!canSubmit) return;
    onConfirm({
      actor_password: password,
      ...(twoFactorEnabled && totpCode.trim()
        ? { actor_totp_code: totpCode.trim() }
        : {}),
    });
  };

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!pending) onClose();
      }}
      title={title}
      maxWidth="max-w-md"
      footer={
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
          <button type="button" disabled={pending} onClick={onClose} className="btn-secondary">
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form={formId}
            disabled={!canSubmit}
            className={
              variant === 'danger'
                ? 'btn-danger'
                : 'btn-primary disabled:opacity-50'
            }
          >
            {pending ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                {pendingLabel ?? confirmLabel}
              </>
            ) : (
              confirmLabel
            )}
          </button>
        </div>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div
            role="alert"
            className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/25"
          >
            {error}
          </div>
        )}
        {description && <div className="text-sm text-[var(--muted-foreground)]">{description}</div>}
        <FormField label={t('users.confirmWithYourPassword')} required>
          {(aria) => (
            <div className="relative">
              <input
                {...aria}
                type={showPassword ? 'text' : 'password'}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                className="form-input pr-11"
                autoComplete="current-password"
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
                value={totpCode}
                onChange={(e) => setTotpCode(e.target.value)}
                placeholder="123456"
                className="form-input text-center tracking-widest"
                required
              />
            )}
          </FormField>
        )}
      </form>
    </Modal>
  );
}
