import { useTranslation } from 'react-i18next';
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
                  <div className="flex items-start justify-between gap-4 text-sm">
                    <span className="text-gray-500 dark:text-slate-400 shrink-0">{t('common.email')}</span>
                    <span className="font-medium text-gray-900 dark:text-slate-100 min-w-0 break-all text-right">
                      {accountDialog.email}
                    </span>
                  </div>
                  <div className="flex items-start justify-between gap-4 text-sm">
                    <span className="text-gray-500 dark:text-slate-400 shrink-0">
                      {t('employees.account.role')}
                    </span>
                    <span className="font-medium text-gray-900 dark:text-slate-100 min-w-0 break-all text-right">
                      {t(`roles.${accountDialog.role}`, { defaultValue: accountDialog.role })}
                    </span>
                  </div>
                  {accountDialog.default_password && (
                    <div className="flex items-start justify-between gap-4 text-sm">
                      <span className="text-gray-500 dark:text-slate-400 shrink-0">
                        {t('employees.account.defaultPassword')}
                      </span>
                      <span className="font-mono font-medium text-gray-900 dark:text-slate-100 min-w-0 break-all text-right">
                        {accountDialog.default_password}
                      </span>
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
