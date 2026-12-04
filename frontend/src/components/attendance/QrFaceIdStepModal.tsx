import { useTranslation } from 'react-i18next';
import { Fingerprint } from 'lucide-react';
import { Modal } from '@/components/ui/Modal';

export function QrFaceIdStepModal({
  open,
  submitting,
  hasToken,
  onConfirm,
  onClose,
}: {
  open: boolean;
  submitting: boolean;
  hasToken: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal
      open={open}
      onClose={() => !submitting && onClose()}
      title={t('attendance.checkin.qrFaceIdStepTitle')}
      maxWidth="max-w-sm"
    >
      <div className="space-y-4 text-center">
        <div className="mx-auto w-12 h-12 rounded-lg bg-[var(--accent-soft)] flex items-center justify-center">
          <Fingerprint className="w-6 h-6 text-[var(--accent-1)]" />
        </div>
        <p className="text-sm text-[var(--muted-foreground)]">
          {t('attendance.checkin.qrFaceIdStepBody')}
        </p>
        <div className="flex flex-col gap-3">
          <button
            type="button"
            disabled={submitting || !hasToken}
            onClick={onConfirm}
            className="btn-primary w-full justify-center py-2.5"
          >
            <Fingerprint className="w-4 h-4" />
            {submitting ? t('attendance.checkin.checkingIn') : t('attendance.checkin.confirmFaceIdButton')}
          </button>
          <button
            type="button"
            disabled={submitting}
            onClick={onClose}
            className="btn-secondary w-full justify-center"
          >
            {t('common.cancel')}
          </button>
        </div>
      </div>
    </Modal>
  );
}
