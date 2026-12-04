import { useTranslation } from 'react-i18next';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import type { LetterType } from '@/types';

export function LetterTemplateModal({
  mode,
  templateFormId,
  templateName,
  setTemplateName,
  templateSubject,
  setTemplateSubject,
  templateBodyHtml,
  setTemplateBodyHtml,
  selectedType,
  isSaving,
  error,
  onSubmit,
  onClose,
}: {
  mode: 'create' | 'edit' | null;
  templateFormId: string;
  templateName: string;
  setTemplateName: (v: string) => void;
  templateSubject: string;
  setTemplateSubject: (v: string) => void;
  templateBodyHtml: string;
  setTemplateBodyHtml: (v: string) => void;
  selectedType: LetterType;
  isSaving: boolean;
  error: string;
  onSubmit: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal
      open={mode !== null}
      onClose={onClose}
      title={mode === 'edit' ? t('letters.editTemplate') : t('letters.saveAsTemplate')}
      maxWidth={mode === 'edit' ? 'max-w-xl' : 'max-w-md'}
      footer={
        <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
          <button type="button" onClick={onClose} className="btn-secondary w-full sm:w-auto">
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form={templateFormId}
            disabled={
              !templateName.trim() ||
              (mode === 'edit' && (!templateSubject.trim() || !templateBodyHtml.trim())) ||
              isSaving
            }
            className="btn-primary w-full sm:w-auto"
          >
            {isSaving
              ? t('common.saving')
              : mode === 'edit'
                ? t('common.saveChanges')
                : t('letters.saveTemplate')}
          </button>
        </div>
      }
    >
      <form
        id={templateFormId}
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit();
        }}
        className="space-y-4"
      >
        {error && (
          <div role="alert" className="bg-red-50 dark:bg-red-500/10 text-red-600 dark:text-red-300 text-sm px-3 py-2 rounded-lg border border-red-200 dark:border-red-500/30">
            {error}
          </div>
        )}
        <FormField label={t('letters.templateName')} required>
          {(aria) => (
            <input
              {...aria}
              type="text"
              value={templateName}
              onChange={(e) => setTemplateName(e.target.value)}
              placeholder={t('letters.templateNamePlaceholder')}
              className="form-input"
              required
            />
          )}
        </FormField>
        {mode === 'edit' ? (
          <>
            <FormField label={t('letters.subject')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="text"
                  value={templateSubject}
                  onChange={(e) => setTemplateSubject(e.target.value)}
                  className="form-input"
                  required
                />
              )}
            </FormField>
            <FormField label={t('letters.bodyHtml')} required>
              {(aria) => (
                <textarea
                  {...aria}
                  value={templateBodyHtml}
                  onChange={(e) => setTemplateBodyHtml(e.target.value)}
                  rows={8}
                  className="form-input font-mono sm:text-sm"
                  required
                />
              )}
            </FormField>
          </>
        ) : (
          <p className="text-sm text-gray-500 dark:text-slate-400">
            {t('letters.type')}: <span className="font-medium text-gray-900 dark:text-slate-100">{t(`letters.types.${selectedType}`)}</span>
          </p>
        )}
      </form>
    </Modal>
  );
}
