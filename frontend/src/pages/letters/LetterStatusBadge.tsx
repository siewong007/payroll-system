import { useTranslation } from 'react-i18next';
import { CheckCircle, Clock, XCircle } from 'lucide-react';

export function StatusBadge({ status }: { status: string }) {
  const { t } = useTranslation();
  if (status === 'sent') {
    return (
      <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-xs font-medium bg-green-50 text-green-700 dark:bg-emerald-500/15 dark:text-emerald-300 whitespace-nowrap">
        <CheckCircle className="w-3 h-3" /> {t('letters.sent')}
      </span>
    );
  }
  if (status === 'failed') {
    return (
      <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-xs font-medium bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-300 whitespace-nowrap">
        <XCircle className="w-3 h-3" /> {t('letters.failed')}
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-xs font-medium bg-yellow-50 text-yellow-700 dark:bg-amber-500/15 dark:text-amber-300 whitespace-nowrap">
      <Clock className="w-3 h-3" /> {t('enums.requestStatus.pending')}
    </span>
  );
}
