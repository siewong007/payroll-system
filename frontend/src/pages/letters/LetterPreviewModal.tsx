import { useTranslation } from 'react-i18next';
import { Loader2, Send } from 'lucide-react';
import { Modal } from '@/components/ui/Modal';
import { buildLetterPreviewSrcDoc } from '@/lib/letterPreview';
import type { PreviewLetterResponse } from '@/types';

export function LetterPreviewModal({
  open,
  preview,
  canSendLetters,
  isSending,
  sendError,
  sendWarning,
  onClose,
  onSend,
}: {
  open: boolean;
  preview: PreviewLetterResponse | null;
  canSendLetters: boolean;
  isSending: boolean;
  sendError: string;
  sendWarning: string;
  onClose: () => void;
  onSend: () => void;
}) {
  const { t } = useTranslation();

  return (
    <Modal
      open={open}
      onClose={() => { if (!isSending) onClose(); }}
      title={t('letters.reviewTitle')}
      maxWidth="max-w-2xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            disabled={isSending}
            className="btn-secondary w-full sm:w-auto"
          >
            {t('common.cancel')}
          </button>
          {canSendLetters && (
            <button
              type="button"
              onClick={onSend}
              disabled={isSending}
              className="btn-primary w-full sm:w-auto"
            >
              {isSending ? (
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
              ) : (
                <Send className="w-4 h-4" aria-hidden="true" />
              )}
              {isSending ? t('common.sending') : t('letters.sendEmail')}
            </button>
          )}
        </div>
      }
    >
      {preview && (
        <div className="space-y-4">
          <div>
            <p className="text-xs text-gray-500 dark:text-slate-400 uppercase font-medium">{t('common.to')}</p>
            <p className="text-sm text-gray-900 dark:text-slate-100 break-words">
              {preview.recipient_name
                ? `${preview.recipient_name} <${preview.recipient_email}>`
                : preview.recipient_email}
            </p>
          </div>
          <div>
            <p className="text-xs text-gray-500 dark:text-slate-400 uppercase font-medium">{t('letters.subject')}</p>
            <p className="text-sm font-medium text-gray-900 dark:text-slate-100 break-words">{preview.subject}</p>
          </div>
          <div>
            <p className="text-xs text-gray-500 dark:text-slate-400 uppercase font-medium mb-2">{t('letters.body')}</p>
            <iframe
              title={t('letters.previewTitle')}
              sandbox=""
              className="w-full min-h-[16rem] border border-gray-200 dark:border-slate-800 rounded-lg bg-white [color-scheme:light]"
              srcDoc={buildLetterPreviewSrcDoc(preview.body_html)}
            />
          </div>

          {sendError && (
            <div role="alert" className="bg-red-50 dark:bg-red-500/10 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-lg border border-red-200 dark:border-red-500/30">
              {sendError}
            </div>
          )}
          {sendWarning && (
            <div role="alert" className="bg-red-50 dark:bg-red-500/10 text-red-600 dark:text-red-300 text-sm px-4 py-3 rounded-lg border border-red-200 dark:border-red-500/30">
              {sendWarning}
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}
