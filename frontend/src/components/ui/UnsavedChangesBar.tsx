import { useEffect, useRef } from 'react';
import { AlertCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { saveShortcutLabel } from '@/lib/shortcuts';

interface UnsavedChangesBarProps {
  isDirty: boolean;
  onDiscard?: () => void;
  onSave?: () => void;
  submitForm?: boolean;
  isSaving?: boolean;
  saveLabel?: string;
}

export function UnsavedChangesBar({
  isDirty,
  onDiscard,
  onSave,
  submitForm = false,
  isSaving = false,
  saveLabel,
}: UnsavedChangesBarProps) {
  const { t } = useTranslation();
  const barRef = useRef<HTMLDivElement>(null);
  const resolvedSaveLabel = saveLabel ?? t('common.saveChanges');

  useEffect(() => {
    if (!isDirty || isSaving || (!onSave && !submitForm)) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
        e.preventDefault();
        if (onSave) {
          onSave();
        } else if (submitForm) {
          const form = barRef.current?.closest('form');
          form?.requestSubmit?.();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isDirty, isSaving, onSave, submitForm]);

  if (!isDirty) return null;

  return (
    <div
      ref={barRef}
      role="status"
      className="animate-slide-up-sm sticky bottom-[max(1rem,env(safe-area-inset-bottom))] z-30 mt-5 flex flex-col gap-3 rounded-lg border border-amber-300 dark:border-amber-500/35 bg-[var(--card)] px-4 py-2.5 shadow-md sm:flex-row sm:items-center sm:justify-between no-print"
    >
      <div className="flex items-center gap-2 text-[13px] font-medium text-amber-800 dark:text-amber-200">
        <AlertCircle className="h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400" aria-hidden="true" />
        <span>{t('ux.unsaved.notice')}</span>
      </div>
      <div className="flex items-center justify-end gap-2 w-full sm:w-auto">
        {onDiscard && (
          <button
            type="button"
            onClick={onDiscard}
            disabled={isSaving}
            className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1.5 text-sm sm:text-xs flex-1 sm:flex-initial"
          >
            {t('common.discard')}
          </button>
        )}
        {(onSave || submitForm) && (
          <button
            type={submitForm ? 'submit' : 'button'}
            onClick={onSave}
            disabled={isSaving}
            aria-label={isSaving ? t('common.saving') : resolvedSaveLabel}
            className="btn-primary min-h-11 sm:min-h-8 sm:!py-1.5 text-sm sm:text-xs flex-1 sm:flex-initial"
          >
            <span>{isSaving ? t('common.saving') : resolvedSaveLabel}</span>
            <kbd
              aria-hidden="true"
              className="hidden sm:inline-flex rounded border border-current/25 px-1 py-0.2 text-[10px] font-medium opacity-80"
            >
              {saveShortcutLabel()}
            </kbd>
          </button>
        )}
      </div>
    </div>
  );
}
