import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Upload, X, FileText, Image, Loader2 } from 'lucide-react';
import { createClaim, uploadFile } from '@/api/claims';
import { PageHeader } from '@/components/ui/PageHeader';
import { getErrorMessage, todayLocalDate } from '@/lib/utils';
import { ALLOWED_CLAIM_EXT_RE, CATEGORIES, claimCategoryLabel, isImageFile } from './claimConstants';

export function CreateClaimForm({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [form, setForm] = useState({
    title: '', description: '', amount: '', category: '',
    expense_date: todayLocalDate(),
    receipt_url: '', receipt_file_name: '',
  });
  const [error, setError] = useState('');
  const [uploading, setUploading] = useState(false);
  const [dragOver, setDragOver] = useState(false);
  const [uploadPreview, setUploadPreview] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: createClaim,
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

  const handleSubmit = () => {
    setError('');
    if (!form.title.trim() || !form.amount || !form.expense_date) {
      setError(t('portal.claims.requiredFields'));
      return;
    }
    const parsedAmount = Number(form.amount);
    if (!Number.isFinite(parsedAmount) || parsedAmount <= 0) {
      setError(t('portal.claims.amountPositive'));
      return;
    }
    if (!form.receipt_url) {
      setError(t('portal.claims.receiptRequired'));
      return;
    }
    mutation.mutate({
      title: form.title.trim(),
      description: form.description || undefined,
      amount: Math.round(parsedAmount * 100),
      category: form.category || undefined,
      expense_date: form.expense_date,
      receipt_url: form.receipt_url || undefined,
      receipt_file_name: form.receipt_file_name || undefined,
    });
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        handleSubmit();
      }}
      className="space-y-6"
    >
      {/* Back button + title */}
      <div className="flex items-center gap-4">
        <button type="button" onClick={onClose} aria-label={t('common.goBack')} className="btn-secondary min-h-11 min-w-11 !px-3 !py-2 shrink-0">
          <ArrowLeft className="w-4 h-4" aria-hidden="true" />
        </button>
        <PageHeader className="mb-0" title={t('portal.claims.createTitle')} subtitle={t('portal.claims.createSubtitle')} />
      </div>

      {error && (
        <div role="alert" className="p-4 bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-300 text-sm rounded-xl border border-red-100 dark:border-red-500/30">
          {error}
        </div>
      )}

      <div className="card !p-0 divide-y divide-gray-100 dark:divide-slate-800">
        {/* Section 1: Basic Info */}
        <div className="p-5 sm:p-6 lg:p-8">
          <div className="section-header">
            <span className="section-number">1</span>
            <span className="section-title">{t('portal.claims.sections.details')}</span>
          </div>
          <div className="space-y-5 max-w-2xl">
            <div>
              <label className="form-label" htmlFor="claim-title">{t('common.title')} *</label>
              <input
                id="claim-title"
                required
                value={form.title}
                onChange={(e) => setForm((prev) => ({ ...prev, title: e.target.value }))}
                className="form-input"
                placeholder={t('portal.claims.titlePlaceholder')}
              />
            </div>
            <div>
              <label className="form-label" htmlFor="claim-desc">{t('common.description')}</label>
              <textarea
                id="claim-desc"
                value={form.description}
                onChange={(e) => setForm((prev) => ({ ...prev, description: e.target.value }))}
                rows={2}
                className="form-input"
                placeholder={t('portal.claims.descriptionPlaceholder')}
              />
            </div>
          </div>
        </div>

        {/* Section 2: Amount & Category */}
        <div className="p-5 sm:p-6 lg:p-8">
          <div className="section-header">
            <span className="section-number">2</span>
            <span className="section-title">{t('portal.claims.sections.amount')}</span>
          </div>
          <div className="grid grid-cols-1 md:grid-cols-3 gap-6 max-w-2xl">
            <div>
              <label className="form-label" htmlFor="claim-amount">{t('portal.claims.amountMyr')} *</label>
              <input
                id="claim-amount"
                type="number" inputMode="decimal" step="0.01" min="0.01"
                required
                value={form.amount}
                onChange={(e) => setForm((prev) => ({ ...prev, amount: e.target.value }))}
                className="form-input tabular-nums" placeholder="0.00"
              />
            </div>
            <div>
              <label className="form-label" htmlFor="claim-category">{t('portal.claims.cols.category')}</label>
              <select
                id="claim-category"
                value={form.category}
                onChange={(e) => setForm((prev) => ({ ...prev, category: e.target.value }))}
                className="form-input"
              >
                <option value="">{t('common.select')}</option>
                {CATEGORIES.map((c) => <option key={c} value={c}>{claimCategoryLabel(c)}</option>)}
              </select>
            </div>
            <div>
              <label className="form-label" htmlFor="claim-date">{t('portal.claims.expenseDate')} *</label>
              <input
                id="claim-date"
                type="date"
                required
                value={form.expense_date}
                onChange={(e) => setForm((prev) => ({ ...prev, expense_date: e.target.value }))}
                className="form-input tabular-nums"
              />
            </div>
          </div>
        </div>

        {/* Section 3: Receipt */}
        <div className="p-5 sm:p-6 lg:p-8">
          <div className="section-header">
            <span className="section-number">3</span>
            <span className="section-title">{t('portal.claims.sections.receipt')} *</span>
          </div>
          <div className="max-w-2xl">
            <span className="form-label">{t('portal.claims.uploadReceipt')} *</span>
            <input
              ref={fileInputRef}
              type="file"
              accept="image/*,.pdf,.doc,.docx,.xls,.xlsx"
              disabled={uploading}
              onChange={handleFileSelect}
              className="sr-only"
              id="receipt-upload"
            />

            {!form.receipt_url ? (
              /* Drop zone / upload button */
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
                className={`flex flex-col items-center justify-center border-2 border-dashed rounded-xl p-8 cursor-pointer transition-colors focus-within:ring-2 focus-within:ring-[var(--ring)]/40 ${
                  uploading || dragOver
                    ? 'border-[var(--accent-1)] bg-gray-50 dark:bg-slate-800/60'
                    : 'border-gray-300 dark:border-slate-700 hover:border-gray-400 dark:hover:border-slate-500 hover:bg-gray-50/50 dark:hover:bg-slate-800/40'
                }`}
              >
                {uploading ? (
                  <div role="status" aria-busy="true" aria-label={t('common.uploading')} className="flex flex-col items-center">
                    <div className="spinner mb-3" />
                    <p className="text-sm font-medium text-gray-700 dark:text-slate-200">{t('common.uploading')}</p>
                  </div>
                ) : (
                  <>
                    <Upload className="w-8 h-8 text-gray-500 dark:text-slate-400 mb-3" aria-hidden="true" />
                    <p className="text-sm font-medium text-gray-700 dark:text-slate-200">{t('portal.claims.clickUpload')}</p>
                    <p className="text-xs text-gray-500 dark:text-slate-400 mt-1">
                      {t('portal.claims.uploadHint')}
                    </p>
                  </>
                )}
              </label>
            ) : (
              /* Uploaded file preview */
              <div className="border border-gray-200 dark:border-slate-700 rounded-xl p-4">
                <div className="flex items-start gap-4">
                  {/* Preview thumbnail or file icon */}
                  {uploadPreview ? (
                    <img
                      src={uploadPreview}
                      alt={t('portal.claims.receiptPreview')}
                      className="w-20 h-20 object-cover rounded-lg border border-gray-200 dark:border-slate-700"
                    />
                  ) : (
                    <div className="w-20 h-20 bg-gray-100 dark:bg-slate-800 rounded-lg flex items-center justify-center shrink-0">
                      {form.receipt_file_name?.toLowerCase().endsWith('.pdf') ? (
                        <FileText className="w-8 h-8 text-red-400" aria-hidden="true" />
                      ) : isImageFile(form.receipt_file_name) ? (
                        <Image className="w-8 h-8 text-gray-500 dark:text-slate-300" aria-hidden="true" />
                      ) : (
                        <FileText className="w-8 h-8 text-gray-500 dark:text-slate-400" aria-hidden="true" />
                      )}
                    </div>
                  )}

                  <div className="flex-1 min-w-0">
                    <p className="text-sm font-medium text-gray-900 dark:text-slate-100 truncate">
                      {form.receipt_file_name}
                    </p>
                    <p className="text-xs text-green-600 dark:text-emerald-400 mt-1">{t('portal.claims.uploadedOk')}</p>
                  </div>

                  <button
                    type="button"
                    onClick={handleRemoveFile}
                    aria-label={t('common.removeFile')}
                    className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-red-500 hover:bg-red-50 dark:hover:bg-red-500/10 rounded-lg transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    title={t('common.removeFile')}
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Actions */}
      <div className="flex flex-col-reverse sm:flex-row sm:justify-end gap-3">
        <button type="button" onClick={onClose} disabled={mutation.isPending} className="btn-secondary">{t('common.cancel')}</button>
        <button type="submit" disabled={mutation.isPending || uploading} className="btn-primary">
          {mutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
          {mutation.isPending ? t('common.creating') : t('portal.claims.createButton')}
        </button>
      </div>
    </form>
  );
}
