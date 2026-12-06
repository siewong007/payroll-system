import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Upload, X, FileText, Image, Loader2 } from 'lucide-react';
import { createClaim, submitClaim, uploadFile } from '@/api/claims';
import { PageHeader } from '@/components/ui/PageHeader';
import { FormField } from '@/components/ui/FormField';
import { localizeCodeLabel, useCodeItems } from '@/hooks/useCodeItems';
import { useToast } from '@/lib/toast';
import { getErrorMessage, parseRmToSen, todayLocalDate } from '@/lib/utils';
import { ALLOWED_CLAIM_EXT_RE, isImageFile } from './claimConstants';

export function CreateClaimForm({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const { getGroup } = useCodeItems(['CLAIM_CATEGORY']);
  const claimCategories = getGroup('CLAIM_CATEGORY');
  const toast = useToast();
  const queryClient = useQueryClient();
  const fileInputRef = useRef<HTMLInputElement>(null);
  const errorRef = useRef<HTMLDivElement>(null);
  const [form, setForm] = useState({
    title: '', description: '', amount: '', category: '',
    expense_date: todayLocalDate(),
    receipt_url: '', receipt_file_name: '',
  });
  const [error, setError] = useState('');
  const [uploading, setUploading] = useState(false);
  const [dragOver, setDragOver] = useState(false);
  const [uploadPreview, setUploadPreview] = useState<string | null>(null);
  const [submitIntent, setSubmitIntent] = useState<'draft' | 'submit'>('submit');

  useEffect(() => {
    if (error) {
      errorRef.current?.scrollIntoView?.({ behavior: 'smooth', block: 'nearest' });
    }
  }, [error]);

  const mutation = useMutation({
    mutationFn: async ({
      submitAfter,
      ...req
    }: Parameters<typeof createClaim>[0] & { submitAfter: boolean }) => {
      const created = await createClaim(req);
      if (submitAfter) {
        try {
          await submitClaim(created.id);
        } catch (err: unknown) {
          // Draft already persisted — notify instead of allowing duplicate creation
          toast.error(getErrorMessage(err, t('portal.claims.submitFailed')));
        }
      }
      return created;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['my-claims'] });
      onClose();
    },
    onError: (err: unknown) => {
      setError(getErrorMessage(err, t('portal.claims.createFailed')));
    },
  });

  const acceptReceiptFile = async (file: File) => {
    if (!ALLOWED_CLAIM_EXT_RE.test(file.name)) {
      setError(t('portal.claims.invalidFileType'));
      if (fileInputRef.current) fileInputRef.current.value = '';
      return;
    }

    // Client-side size check (10 MB)
    if (file.size > 10 * 1024 * 1024) {
      setError(t('portal.claims.fileTooLarge'));
      if (fileInputRef.current) fileInputRef.current.value = '';
      return;
    }

    setError('');
    setUploading(true);

    // Show preview for images
    if (file.type.startsWith('image/')) {
      const reader = new FileReader();
      reader.onload = (ev) => setUploadPreview(ev.target?.result as string);
      reader.readAsDataURL(file);
    } else {
      setUploadPreview(null);
    }

    try {
      const result = await uploadFile(file);
      setForm((prev) => ({ ...prev, receipt_url: result.url, receipt_file_name: result.file_name }));
    } catch (err: unknown) {
      setError(getErrorMessage(err, t('portal.claims.uploadFailed')));
      setUploadPreview(null);
    } finally {
      setUploading(false);
      if (fileInputRef.current) {
        fileInputRef.current.value = '';
      }
    }
  };

  const handleFileSelect = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    await acceptReceiptFile(file);
  };

  const handleRemoveFile = () => {
    setForm((prev) => ({ ...prev, receipt_url: '', receipt_file_name: '' }));
    setUploadPreview(null);
    if (fileInputRef.current) fileInputRef.current.value = '';
  };

  const handleSubmit = (submitAfter = submitIntent === 'submit') => {
    setError('');
    if (!form.title.trim() || !form.amount || !form.expense_date) {
      setError(t('portal.claims.requiredFields'));
      return;
    }
    const amountSen = parseRmToSen(form.amount);
    if (amountSen === null || amountSen <= 0) {
      setError(t('portal.claims.amountPositive'));
      return;
    }
    if (!form.receipt_url) {
      setError(t('portal.claims.receiptRequired'));
      return;
    }
    setSubmitIntent(submitAfter ? 'submit' : 'draft');
    mutation.mutate({
      title: form.title.trim(),
      description: form.description || undefined,
      amount: amountSen,
      category: form.category || undefined,
      expense_date: form.expense_date,
      receipt_url: form.receipt_url || undefined,
      receipt_file_name: form.receipt_file_name || undefined,
      submitAfter,
    });
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        handleSubmit(true);
      }}
      className="space-y-6"
    >
      <div className="flex items-center gap-3 sm:gap-4">
        <button type="button" onClick={onClose} aria-label={t('common.goBack')} className="btn-secondary min-w-11 sm:min-w-9 !px-3 shrink-0">
          <ArrowLeft className="w-4 h-4" aria-hidden="true" />
        </button>
        <PageHeader className="mb-0 flex-1 min-w-0" title={t('portal.claims.createTitle')} subtitle={t('portal.claims.createSubtitle')} />
      </div>

      {error && (
        <div ref={errorRef} role="alert" className="p-4 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-lg border border-red-200 dark:border-red-500/30">
          {error}
        </div>
      )}

      <div className="surface-panel divide-y divide-[var(--border)]">
        {/* Section 1: Receipt first so mobile users can upload and read details from it */}
        <div className="p-4 sm:p-5">
          <div className="section-header">
            <span className="section-number">1</span>
            <h2 className="section-title">{t('portal.claims.sections.receipt')}</h2>
          </div>
          <div className="max-w-2xl">
            <span className="form-label">{t('portal.claims.uploadReceipt')} *</span>

            {!form.receipt_url ? (
              <label
                htmlFor="receipt-upload"
                onDragOver={(e) => { e.preventDefault(); if (!uploading) setDragOver(true); }}
                onDragLeave={() => setDragOver(false)}
                onDrop={(e) => {
                  e.preventDefault();
                  setDragOver(false);
                  if (uploading) return;
                  const dropped = e.dataTransfer.files?.[0];
                  if (dropped) void acceptReceiptFile(dropped);
                }}
                className={`relative flex flex-col items-center justify-center border-2 border-dashed rounded-lg p-6 sm:p-8 cursor-pointer transition-colors focus-within:ring-2 focus-within:ring-[var(--ring)] ${
                  uploading || dragOver
                    ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]'
                    : 'border-[var(--border-strong)] hover:border-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)]/60'
                }`}
              >
                <input
                  ref={fileInputRef}
                  type="file"
                  accept="image/*,.pdf,.doc,.docx,.xls,.xlsx"
                  disabled={uploading}
                  onChange={handleFileSelect}
                  className="sr-only"
                  id="receipt-upload"
                />
                {uploading ? (
                  <div role="status" aria-busy="true" aria-label={t('common.uploading')} className="flex flex-col items-center">
                    <Loader2 className="w-6 h-6 animate-spin text-[var(--accent-1)] mb-3" aria-hidden="true" />
                    <p className="text-sm font-medium text-[var(--foreground)]">{t('common.uploading')}</p>
                  </div>
                ) : (
                  <>
                    <Upload className="w-8 h-8 text-[var(--muted-foreground)] mb-3" aria-hidden="true" />
                    <p className="text-sm font-medium text-[var(--foreground)] text-center">{t('portal.claims.clickUpload')}</p>
                    <p className="text-xs text-[var(--muted-foreground)] mt-1 text-center">
                      {t('portal.claims.uploadHint')}
                    </p>
                  </>
                )}
              </label>
            ) : (
              <div className="border border-[var(--border)] rounded-lg p-3 sm:p-4">
                <div className="flex items-start gap-3 sm:gap-4 min-w-0">
                  {uploadPreview ? (
                    <img
                      src={uploadPreview}
                      alt={t('portal.claims.receiptPreview')}
                      className="w-16 h-16 sm:w-20 sm:h-20 shrink-0 object-cover rounded-lg border border-[var(--border)]"
                    />
                  ) : (
                    <div className="w-16 h-16 sm:w-20 sm:h-20 bg-[var(--surface-subtle)] rounded-lg flex items-center justify-center shrink-0">
                      {form.receipt_file_name?.toLowerCase().endsWith('.pdf') ? (
                        <FileText className="w-8 h-8 text-red-500 dark:text-red-400" aria-hidden="true" />
                      ) : isImageFile(form.receipt_file_name) ? (
                        <Image className="w-8 h-8 text-[var(--muted-foreground)]" aria-hidden="true" />
                      ) : (
                        <FileText className="w-8 h-8 text-[var(--muted-foreground)]" aria-hidden="true" />
                      )}
                    </div>
                  )}

                  <div className="flex-1 min-w-0">
                    <p className="text-sm font-medium text-[var(--foreground)] truncate">
                      {form.receipt_file_name}
                    </p>
                    <p className="text-xs text-emerald-600 dark:text-emerald-400 mt-1">{t('portal.claims.uploadedOk')}</p>
                  </div>

                  <button
                    type="button"
                    onClick={handleRemoveFile}
                    aria-label={t('common.removeFile')}
                    className="btn-ghost shrink-0 min-w-11 sm:min-w-8 !p-0 text-[var(--muted-foreground)] hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10"
                    title={t('common.removeFile')}
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Section 2: Basic Info */}
        <div className="p-4 sm:p-5">
          <div className="section-header">
            <span className="section-number">2</span>
            <h2 className="section-title">{t('portal.claims.sections.details')}</h2>
          </div>
          <div className="space-y-4 max-w-2xl">
            <FormField label={t('common.title')} required>
              {(aria) => (
                <input
                  {...aria}
                  required
                  value={form.title}
                  onChange={(e) => setForm((prev) => ({ ...prev, title: e.target.value }))}
                  className="form-input"
                  placeholder={t('portal.claims.titlePlaceholder')}
                />
              )}
            </FormField>
            <FormField label={t('common.description')}>
              {(aria) => (
                <textarea
                  {...aria}
                  value={form.description}
                  onChange={(e) => setForm((prev) => ({ ...prev, description: e.target.value }))}
                  rows={2}
                  className="form-input"
                  placeholder={t('portal.claims.descriptionPlaceholder')}
                />
              )}
            </FormField>
          </div>
        </div>

        {/* Section 3: Amount & Category */}
        <div className="p-4 sm:p-5">
          <div className="section-header">
            <span className="section-number">3</span>
            <h2 className="section-title">{t('portal.claims.sections.amount')}</h2>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4 sm:gap-5 max-w-2xl">
            <FormField label={t('portal.claims.amountMyr')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="number"
                  inputMode="decimal"
                  step="0.01"
                  min="0.01"
                  required
                  value={form.amount}
                  onChange={(e) => setForm((prev) => ({ ...prev, amount: e.target.value }))}
                  className="form-input tabular-nums"
                  placeholder="0.00"
                />
              )}
            </FormField>
            <FormField label={t('portal.claims.cols.category')}>
              {(aria) => (
                <select
                  {...aria}
                  value={form.category}
                  onChange={(e) => setForm((prev) => ({ ...prev, category: e.target.value }))}
                  className="form-input"
                >
                  <option value="">{t('common.select')}</option>
                  {claimCategories.map((c) => (
                    <option key={c.id} value={c.code}>
                      {localizeCodeLabel(c, i18n.language)}
                    </option>
                  ))}
                </select>
              )}
            </FormField>
            <FormField label={t('portal.claims.expenseDate')} required>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  required
                  value={form.expense_date}
                  onChange={(e) => setForm((prev) => ({ ...prev, expense_date: e.target.value }))}
                  className="form-input min-w-0 max-w-full tabular-nums"
                />
              )}
            </FormField>
          </div>
        </div>
      </div>

      {/* Actions */}
      <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-3">
        <button type="button" onClick={onClose} disabled={mutation.isPending} className="btn-secondary">{t('common.cancel')}</button>
        <button
          type="button"
          onClick={() => handleSubmit(false)}
          disabled={mutation.isPending || uploading}
          className="btn-secondary"
        >
          {mutation.isPending && submitIntent === 'draft' && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
          {t('portal.claims.createButton')}
        </button>
        <button type="submit" disabled={mutation.isPending || uploading} className="btn-primary">
          {mutation.isPending && submitIntent === 'submit' && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
          {mutation.isPending && submitIntent === 'submit' ? t('common.submitting') : t('portal.claims.createAndSubmit')}
        </button>
      </div>
    </form>
  );
}
