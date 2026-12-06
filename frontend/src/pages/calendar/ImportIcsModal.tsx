import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation } from '@tanstack/react-query';
import { Download, Link as LinkIcon, Loader2, Upload, X } from 'lucide-react';
import { importIcs, importIcsFile } from '@/api/calendar';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { getErrorMessage } from '@/lib/utils';

export function ImportIcsModal({
  open,
  onClose,
  onSuccess,
}: {
  open: boolean;
  onClose: () => void;
  onSuccess: () => void;
}) {
  const { t } = useTranslation();
  const formId = useId();
  const [importMode, setImportMode] = useState<'url' | 'file'>('file');
  const [url, setUrl] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [result, setResult] = useState<{ count: number } | null>(null);
  const [error, setError] = useState('');

  const urlMutation = useMutation({
    mutationFn: importIcs,
    onSuccess: (data) => {
      setResult({ count: data.length });
      onSuccess();
    },
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('calendar.importUrlFailed')));
    },
  });

  const fileMutation = useMutation({
    mutationFn: importIcsFile,
    onSuccess: (data) => {
      setResult({ count: data.length });
      onSuccess();
    },
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('calendar.importFileFailed')));
    },
  });

  const isPending = urlMutation.isPending || fileMutation.isPending;

  const acceptIcsFile = (picked: File) => {
    const lower = picked.name.toLowerCase();
    if (!lower.endsWith('.ics') && !lower.endsWith('.ical')) {
      setError(t('calendar.invalidIcsFile'));
      return;
    }
    if (picked.size > 2 * 1024 * 1024) {
      setError(t('serverErrors.fileTooLargeMaximumSizeIsXMb', { arg0: 2 }));
      return;
    }
    setError('');
    setResult(null);
    setFile(picked);
  };

  const handleImport = () => {
    setError('');
    setResult(null);
    if (importMode === 'url') {
      if (!url.trim()) {
        setError(t('calendar.urlRequired'));
        return;
      }
      urlMutation.mutate(url.trim());
    } else {
      if (!file) {
        setError(t('calendar.fileRequired'));
        return;
      }
      fileMutation.mutate(file);
    }
  };

  const handleClose = () => {
    setUrl('');
    setFile(null);
    setDragOver(false);
    setResult(null);
    setError('');
    onClose();
  };

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!isPending) handleClose();
      }}
      title={t('calendar.importTitle')}
      footer={
        <div className="flex flex-col-reverse sm:flex-row justify-end gap-2">
          <button
            type="button"
            disabled={isPending}
            onClick={handleClose}
            className="btn-secondary w-full sm:w-auto disabled:opacity-50"
          >
            {result ? t('common.done') : t('common.cancel')}
          </button>
          {!result && (
            <button
              type="submit"
              form={formId}
              disabled={isPending}
              className="btn-primary w-full sm:w-auto disabled:opacity-50"
            >
              {isPending ? (
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
              ) : (
                <Download className="w-4 h-4" aria-hidden="true" />
              )}
              {isPending ? t('common.importing') : t('calendar.importHolidays')}
            </button>
          )}
        </div>
      }
    >
      <form
        id={formId}
        onSubmit={(e) => {
          e.preventDefault();
          handleImport();
        }}
        className="space-y-4"
      >
        <p className="text-sm text-[var(--muted-foreground)]">
          {t('calendar.importDescription')}
        </p>

        {/* Mode Toggle */}
        <div className="tab-group w-full">
          <button
            type="button"
            aria-pressed={importMode === 'file'}
            onClick={() => { setImportMode('file'); setError(''); }}
            className={`tab-item flex-1 justify-center ${importMode === 'file' ? 'tab-item-active' : ''}`}
          >
            <Upload className="w-4 h-4" aria-hidden="true" />
            {t('calendar.uploadFile')}
          </button>
          <button
            type="button"
            aria-pressed={importMode === 'url'}
            onClick={() => { setImportMode('url'); setError(''); }}
            className={`tab-item flex-1 justify-center ${importMode === 'url' ? 'tab-item-active' : ''}`}
          >
            <LinkIcon className="w-4 h-4" aria-hidden="true" />
            {t('calendar.pasteUrl')}
          </button>
        </div>

        {importMode === 'file' ? (
          <div>
            <span className="form-label">{t('calendar.icsFile')}</span>
            <label
              onDragOver={(e) => { e.preventDefault(); setDragOver(true); }}
              onDragLeave={() => setDragOver(false)}
              onDrop={(e) => {
                e.preventDefault();
                setDragOver(false);
                const dropped = e.dataTransfer.files?.[0];
                if (dropped) acceptIcsFile(dropped);
              }}
              className={`flex flex-col items-center justify-center w-full min-h-32 py-4 border-2 border-dashed rounded-xl cursor-pointer transition-all focus-within:ring-2 focus-within:ring-[var(--ring)] ${
                dragOver || file
                  ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]/50'
                  : 'border-[var(--border-strong)] hover:border-[var(--accent-1)] hover:bg-[var(--surface-subtle)]/60'
              }`}
            >
              <div className="flex flex-col items-center justify-center px-4 text-center">
                <Upload className={`w-8 h-8 mb-2 ${file ? 'text-[var(--foreground)]' : 'text-[var(--subtle-foreground)]'}`} aria-hidden="true" />
                {file ? (
                  <>
                    <p className="text-sm font-medium text-[var(--foreground)] break-all">{file.name}</p>
                    <p className="text-xs text-[var(--muted-foreground)] mt-0.5 tabular-nums">{(file.size / 1024).toFixed(1)} KB</p>
                  </>
                ) : (
                  <>
                    {/* i18n-ok: `.ics` is a file extension, not copy */}
                    <p className="text-sm text-[var(--foreground)]">{t('calendar.clickToSelect')} <span className="font-medium">.ics</span></p>
                    <p className="text-xs text-[var(--muted-foreground)] mt-0.5">{t('calendar.orDragDrop')}</p>
                  </>
                )}
              </div>
              <input
                type="file"
                accept=".ics,.ical"
                className="sr-only"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.currentTarget.value = '';
                  if (f) acceptIcsFile(f);
                }}
              />
            </label>
            {file && (
              <div className="mt-2 flex justify-end">
                <button
                  type="button"
                  onClick={() => {
                    setFile(null);
                    setError('');
                    setResult(null);
                  }}
                  className="btn-ghost min-h-11 sm:min-h-8 sm:!text-xs text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10"
                >
                  <X className="w-3.5 h-3.5" aria-hidden="true" />
                  {t('common.removeFile')}
                </button>
              </div>
            )}
            <p className="text-xs text-[var(--muted-foreground)] mt-2">
              {t('calendar.icsExportHint')}
            </p>
          </div>
        ) : (
          <div>
            <FormField label={t('calendar.icsUrl')}>
              {(aria) => (
                <input
                  {...aria}
                  type="url"
                  value={url}
                  onChange={(e) => setUrl(e.target.value)}
                  className="form-input"
                  placeholder="https://calendar.google.com/calendar/ical/..."
                />
              )}
            </FormField>
            <details className="surface-panel bg-[var(--surface-subtle)]/70 px-3 py-2 mt-2 text-xs text-[var(--muted-foreground)]">
              <summary className="min-h-11 sm:min-h-0 flex items-center font-medium text-[var(--foreground)] cursor-pointer rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]">
                {t('calendar.icsHowTo')}
              </summary>
              <ol className="list-decimal list-inside space-y-0.5 mt-1.5 pb-1">
                <li>{t('calendar.icsStep1')}</li>
                <li>{t('calendar.icsStep2')}</li>
                <li>{t('calendar.icsStep3')}</li>
              </ol>
            </details>
          </div>
        )}

        {error && (
          <div role="alert" className="p-3 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-100 dark:border-red-500/30">
            {error}
          </div>
        )}

        {result && (
          <div role="status" className="p-3 bg-emerald-50 dark:bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 text-sm rounded-lg border border-emerald-100 dark:border-emerald-500/30">
            {t('calendar.importSuccess', { count: result.count })}
          </div>
        )}
      </form>
    </Modal>
  );
}
