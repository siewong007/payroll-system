import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, Copy } from 'lucide-react';
import { type EmployeeAccountInfo } from '@/api/employees';
import { Modal } from '@/components/ui/Modal';

export function EmployeeAccountDialog({
  accountDialog,
  onDone,
}: {
  accountDialog: EmployeeAccountInfo | null;
  onDone: () => void;
}) {
  const { t } = useTranslation();
  const [copiedField, setCopiedField] = useState<'email' | 'password' | null>(null);

  const handleCopy = async (field: 'email' | 'password', value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedField(field);
      window.setTimeout(() => setCopiedField((prev) => (prev === field ? null : prev)), 2000);
    } catch {
      // Clipboard unavailable — values remain selectable text
    }
  };

  return (
      <Modal
        open={accountDialog !== null}
        onClose={() => {
          onDone();
        }}
        title={
          accountDialog?.created
            ? t('employees.account.createdTitle')
            : t('employees.account.noticeTitle')
        }
        maxWidth="max-w-md"
        footer={
          <div className="flex justify-end">
            <button
              type="button"
              onClick={() => {
                onDone();
              }}
              className="btn-primary w-full sm:w-auto"
            >
              {t('common.done')}
            </button>
          </div>
        }
      >
        {accountDialog && (
          <div className="space-y-4">
            {accountDialog.created ? (
              <>
                <p className="text-sm text-gray-600 dark:text-slate-300">
                  {t('employees.account.createdBody')}
                </p>
                <div className="bg-gray-50 dark:bg-slate-950/60 rounded-xl p-4 space-y-3">
                  <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between sm:gap-3 text-sm">
                    <span className="text-gray-500 dark:text-slate-400 shrink-0">{t('common.email')}</span>
                    <div className="flex items-center justify-between sm:justify-end gap-2 min-w-0">
                      <span className="font-medium text-gray-900 dark:text-slate-100 min-w-0 break-all sm:text-right">
                        {accountDialog.email}
                      </span>
                      {accountDialog.email && (
                        <button
                          type="button"
                          onClick={() => void handleCopy('email', accountDialog.email!)}
                          aria-label={`${t('common.copy')} — ${t('common.email')}`}
                          className="shrink-0 min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center rounded-lg border border-gray-200 dark:border-slate-700 bg-white dark:bg-slate-900 text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {copiedField === 'email' ? (
                            <Check className="w-4 h-4 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                          ) : (
                            <Copy className="w-4 h-4" aria-hidden="true" />
                          )}
                        </button>
                      )}
                    </div>
                  </div>
                  <div className="flex flex-col gap-0.5 sm:flex-row sm:items-center sm:justify-between sm:gap-3 text-sm">
                    <span className="text-gray-500 dark:text-slate-400 shrink-0">
                      {t('employees.account.role')}
                    </span>
                    <span className="font-medium text-gray-900 dark:text-slate-100 min-w-0 break-all sm:text-right">
                      {t(`roles.${accountDialog.role}`, { defaultValue: accountDialog.role })}
                    </span>
                  </div>
                  {accountDialog.default_password && (
                    <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between sm:gap-3 text-sm">
                      <span className="text-gray-500 dark:text-slate-400 shrink-0">
                        {t('employees.account.defaultPassword')}
                      </span>
                      <div className="flex items-center justify-between sm:justify-end gap-2 min-w-0">
                        <span className="font-mono font-medium text-gray-900 dark:text-slate-100 min-w-0 break-all sm:text-right">
                          {accountDialog.default_password}
                        </span>
                        <button
                          type="button"
                          onClick={() => void handleCopy('password', accountDialog.default_password!)}
                          aria-label={`${t('common.copy')} — ${t('employees.account.defaultPassword')}`}
                          className="shrink-0 min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center rounded-lg border border-gray-200 dark:border-slate-700 bg-white dark:bg-slate-900 text-gray-600 dark:text-slate-300 hover:bg-gray-100 dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                        >
                          {copiedField === 'password' ? (
                            <Check className="w-4 h-4 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                          ) : (
                            <Copy className="w-4 h-4" aria-hidden="true" />
                          )}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
                <p className="text-xs text-amber-600 dark:text-amber-300 bg-amber-50 dark:bg-amber-500/10 rounded-lg px-3 py-2">
                  {accountDialog.default_password ? t('employees.account.adviseChange') : accountDialog.message}
                </p>
              </>
            ) : (
              <div className="bg-amber-50 dark:bg-amber-500/10 rounded-xl p-4">
                <p className="text-sm text-amber-800 dark:text-amber-200">
                  {accountDialog.message}
                </p>
              </div>
            )}
          </div>
        )}
      </Modal>
  );
}
