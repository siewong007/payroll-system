import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Fingerprint, Plus, Trash2, Pencil, Check, X, Eye, EyeOff } from 'lucide-react';
import { listPasskeys, deletePasskey, renamePasskey, passkeyRegisterBegin, passkeyRegisterComplete } from '@/api/passkey';
import type { PasskeyInfo } from '@/api/passkey';
import { totpStatus } from '@/api/totp';
import { FormField } from '@/components/ui/FormField';
import { createPasskeyCredential, isWebAuthnSupported } from '@/lib/webauthn';
import { formatDate, getErrorMessage } from '@/lib/utils';
import { Modal } from '@/components/ui/Modal';

export function PasskeyManagement() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [registering, setRegistering] = useState(false);
  const [newName, setNewName] = useState('');
  const [password, setPassword] = useState('');
  const [totpCode, setTotpCode] = useState('');
  const [showNameInput, setShowNameInput] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editName, setEditName] = useState('');
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [deletePassword, setDeletePassword] = useState('');
  const [showDeletePassword, setShowDeletePassword] = useState(false);
  const [deleteTotpCode, setDeleteTotpCode] = useState('');
  const [deleteError, setDeleteError] = useState('');
  const [showRegisterPassword, setShowRegisterPassword] = useState(false);
  const [error, setError] = useState('');
  const [success, setSuccess] = useState('');

  const { data: passkeys, isLoading } = useQuery({
    queryKey: ['passkeys'],
    queryFn: listPasskeys,
  });
  const totpQuery = useQuery({
    queryKey: ['totp-status'],
    queryFn: async () => (await totpStatus()) ?? { enabled: false },
    retry: false,
  });
  const twoFactorEnabled = Boolean(totpQuery.data?.enabled);

  const closeDeleteModal = () => {
    setDeletingId(null);
    setDeletePassword('');
    setShowDeletePassword(false);
    setDeleteTotpCode('');
    setDeleteError('');
  };

  const deleteMutation = useMutation({
    mutationFn: ({ id, pw, code }: { id: string; pw: string; code?: string }) =>
      deletePasskey(id, pw, code),
    onSuccess: () => {
      setError('');
      queryClient.invalidateQueries({ queryKey: ['passkeys'] });
      closeDeleteModal();
      setSuccess(t('auth.passkeys.deleted'));
      setTimeout(() => setSuccess(''), 3000);
    },
    onError: (err: unknown) => setDeleteError(getErrorMessage(err, t('common.error'))),
  });

  const renameMutation = useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => renamePasskey(id, name),
    onSuccess: () => {
      setError('');
      queryClient.invalidateQueries({ queryKey: ['passkeys'] });
      setEditingId(null);
    },
    onError: (err: unknown) => setError(getErrorMessage(err, t('common.error'))),
  });

  if (!isWebAuthnSupported()) {
    return null;
  }

  const handleRegister = async () => {
    setError('');
    setRegistering(true);
    try {
      // Step 1: Get challenge from server
      const { challenge_id, options } = await passkeyRegisterBegin(
        password,
        ...(twoFactorEnabled && totpCode.trim() ? [totpCode.trim()] : []),
      );

      // Step 2: Browser WebAuthn ceremony
      const credential = await createPasskeyCredential(options.publicKey);

      // Step 3: Send credential to server
      const name = newName.trim() || t('auth.passkeys.defaultName');
      await passkeyRegisterComplete(challenge_id, credential, name);

      queryClient.invalidateQueries({ queryKey: ['passkeys'] });
      setShowNameInput(false);
      setNewName('');
      setPassword('');
      setTotpCode('');
      setSuccess(t('auth.passkeys.registered'));
      setTimeout(() => setSuccess(''), 3000);
    } catch (err: unknown) {
      console.error('Passkey registration error:', err);
      setError(getErrorMessage(err, t('auth.passkeys.registerFailed')));
    } finally {
      setRegistering(false);
    }
  };

  return (
    <div className="card">
      <div className="section-header">
        <div className="flex items-center gap-2">
          <Fingerprint className="w-4 h-4 text-gray-400 dark:text-slate-400" />
          <span className="section-title">{t('auth.passkeys.title')}</span>
        </div>
        {passkeys && passkeys.length > 0 && (
          <span className="badge badge-cancelled ml-auto">{passkeys.length}</span>
        )}
      </div>

      <p className="text-sm text-gray-500 dark:text-slate-400 mb-4">
        {t('auth.passkeys.description')}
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

      {isLoading ? (
        <div className="flex justify-center py-8">
          <div className="animate-spin rounded-full h-6 w-6 border-b-2 border-[var(--foreground)]" />
        </div>
      ) : (
        <div className="space-y-2 mb-4">
          {(!passkeys || passkeys.length === 0) ? (
            <p className="text-sm text-[var(--muted-foreground)] py-4 text-center">{t('auth.passkeys.empty')}</p>
          ) : (
            passkeys.map((pk: PasskeyInfo) => (
              <div
                key={pk.id}
                className="flex items-center gap-3 p-3 rounded-lg border border-[var(--border)] hover:bg-[var(--surface-subtle)] transition-colors"
              >
                <Fingerprint className="w-5 h-5 text-gray-400 dark:text-slate-400 shrink-0" />
                <div className="flex-1 min-w-0">
                  {editingId === pk.id ? (
                    <div className="flex flex-col sm:flex-row sm:items-center gap-2">
                      <input
                        type="text"
                        value={editName}
                        onChange={(e) => setEditName(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' && editName.trim()) {
                            renameMutation.mutate({ id: pk.id, name: editName.trim() });
                          } else if (e.key === 'Escape') {
                            setEditingId(null);
                          }
                        }}
                        aria-label={t('auth.passkeys.rename')}
                        className="form-input flex-1 min-w-0"
                        autoFocus
                      />
                      <div className="flex items-center gap-1.5 self-end sm:self-auto shrink-0">
                        <button
                          type="button"
                          onClick={() => renameMutation.mutate({ id: pk.id, name: editName.trim() })}
                          disabled={!editName.trim() || renameMutation.isPending}
                          aria-label={t('common.save')}
                          className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-green-600 dark:text-emerald-400 hover:bg-green-50 dark:hover:bg-emerald-500/15 rounded-lg disabled:opacity-50"
                        >
                          <Check className="w-4 h-4" />
                        </button>
                        <button
                          type="button"
                          onClick={() => setEditingId(null)}
                          aria-label={t('common.cancel')}
                          className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] rounded-lg"
                        >
                          <X className="w-4 h-4" />
                        </button>
                      </div>
                    </div>
                  ) : (
                    <>
                      <p className="text-sm font-medium text-[var(--foreground)] truncate">{pk.credential_name}</p>
                      <p className="text-xs text-[var(--muted-foreground)]">
                        {t('auth.passkeys.added', { date: formatDate(pk.created_at) })}
                        {pk.last_used_at && ` · ${t('auth.passkeys.lastUsed', { date: formatDate(pk.last_used_at) })}`}
                      </p>
                    </>
                  )}
                </div>
                {editingId !== pk.id && (
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={() => { setEditingId(pk.id); setEditName(pk.credential_name); }}
                      aria-label={t('auth.passkeys.rename')}
                      title={t('auth.passkeys.rename')}
                      className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)] rounded-lg"
                    >
                      <Pencil className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setDeleteError('');
                        setDeletingId(pk.id);
                      }}
                      aria-label={t('auth.passkeys.delete')}
                      title={t('auth.passkeys.delete')}
                      className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-[var(--muted-foreground)] hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10 rounded-lg"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      )}

      {/* Register new passkey */}
      {showNameInput ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleRegister();
          }}
          className="space-y-3 rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)]/40 p-3.5"
        >
          <FormField label={t('auth.passkeys.namePlaceholder')}>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder={t('auth.passkeys.namePlaceholder')}
                className="form-input"
                autoFocus
              />
            )}
          </FormField>
          <FormField label={t('auth.twoFactor.currentPasswordPlaceholder')} required>
            {(aria) => (
              <div className="relative">
                <input
                  {...aria}
                  type={showRegisterPassword ? 'text' : 'password'}
                  autoComplete="current-password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                  className="form-input pr-11"
                />
                <button
                  type="button"
                  onClick={() => setShowRegisterPassword((v) => !v)}
                  aria-label={showRegisterPassword ? t('a11y.hidePassword') : t('a11y.showPassword')}
                  aria-pressed={showRegisterPassword}
                  className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
                >
                  {showRegisterPassword ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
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
                />
              )}
            </FormField>
          )}
          <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={() => {
                setShowNameInput(false);
                setNewName('');
                setPassword('');
                setShowRegisterPassword(false);
                setTotpCode('');
              }}
              className="btn-secondary w-full sm:w-auto"
            >
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={registering || !password || (twoFactorEnabled && !totpCode.trim())}
              className="btn-primary w-full sm:w-auto"
            >
              {registering ? t('auth.passkeys.registering') : t('auth.passkeys.register')}
            </button>
          </div>
        </form>
      ) : (
        <button
          type="button"
          onClick={() => setShowNameInput(true)}
          className="min-h-11 inline-flex items-center gap-2 text-sm font-semibold text-[var(--accent-1)] hover:opacity-80 transition-opacity"
        >
          <Plus className="w-4 h-4" />
          {t('auth.passkeys.add')}
        </button>
      )}

      <Modal
        open={deletingId !== null}
        onClose={closeDeleteModal}
        title={t('auth.passkeys.deleteTitle')}
        maxWidth="max-w-md"
        footer={
          <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-2">
            <button type="button" className="btn-secondary w-full sm:w-auto" onClick={closeDeleteModal}>
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              form="delete-passkey-form"
              disabled={deleteMutation.isPending || !deletePassword || (twoFactorEnabled && !deleteTotpCode.trim())}
              className="btn-danger w-full sm:w-auto"
            >
              {deleteMutation.isPending ? t('auth.passkeys.deleting') : t('auth.passkeys.deleteSubmit')}
            </button>
          </div>
        }
      >
        <form
          id="delete-passkey-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (!deletingId || !deletePassword || (twoFactorEnabled && !deleteTotpCode.trim())) return;
            setDeleteError('');
            deleteMutation.mutate({
              id: deletingId,
              pw: deletePassword,
              ...(twoFactorEnabled && deleteTotpCode.trim() ? { code: deleteTotpCode.trim() } : {}),
            });
          }}
          className="space-y-4"
        >
          {deleteError && (
            <div role="alert" className="bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 text-red-700 dark:text-red-300 text-sm px-3.5 py-2.5 rounded-lg">
              {deleteError}
            </div>
          )}
          <p className="text-sm text-[var(--muted-foreground)]">
            {t('auth.passkeys.deleteBody')}
          </p>
          <FormField label={t('auth.twoFactor.confirmPasswordPrompt')} required>
            {(aria) => (
              <div className="relative">
                <input
                  {...aria}
                  type={showDeletePassword ? 'text' : 'password'}
                  autoComplete="current-password"
                  value={deletePassword}
                  onChange={(e) => setDeletePassword(e.target.value)}
                  placeholder={t('auth.twoFactor.currentPasswordPlaceholder')}
                  className="form-input pr-11"
                  required
                />
                <button
                  type="button"
                  onClick={() => setShowDeletePassword((v) => !v)}
                  aria-label={showDeletePassword ? t('a11y.hidePassword') : t('a11y.showPassword')}
                  aria-pressed={showDeletePassword}
                  className="absolute inset-y-0 right-0 flex items-center px-3 min-w-11 justify-center text-[var(--muted-foreground)] hover:text-[var(--foreground)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] rounded-r-md transition-colors"
                >
                  {showDeletePassword ? <EyeOff className="w-4 h-4" aria-hidden="true" /> : <Eye className="w-4 h-4" aria-hidden="true" />}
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
                  value={deleteTotpCode}
                  onChange={(e) => setDeleteTotpCode(e.target.value)}
                  placeholder="123456"
                  className="form-input text-center tracking-widest"
                  required
                />
              )}
            </FormField>
          )}
        </form>
      </Modal>
    </div>
  );
}
