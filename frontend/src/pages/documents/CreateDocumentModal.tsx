import { useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation } from '@tanstack/react-query';
import { Link as LinkIcon, Loader2, Upload, X } from 'lucide-react';
import { getDocumentCategories, createDocument } from '@/api/documents';
import { uploadFile } from '@/api/portal';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { usePermissions } from '@/hooks/usePermissions';
import { useToast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';
import { ALLOWED_UPLOAD_ACCEPT, MAX_UPLOAD_BYTES } from './documentUtils';

export function CreateDocumentModal({
  defaultEmployeeId,
  defaultEmployeeLabel,
  canMarkConfidential,
  onClose,
  onCreated,
}: {
  defaultEmployeeId?: string;
  defaultEmployeeLabel?: string;
  canMarkConfidential: boolean;
  onClose: () => void;
  onCreated: () => void;
}) {
  const { t } = useTranslation();
  const { can } = usePermissions();
  const canViewEmployees = can('view_employees');
  const toast = useToast();
  const formId = useId();
  const fileInputRef = useRef<HTMLInputElement>(null);
  const errorRef = useRef<HTMLDivElement>(null);

  const { data: categories } = useQuery({
    queryKey: ['document-categories'],
    queryFn: getDocumentCategories,
  });

  const [form, setForm] = useState({
    title: '',
    description: '',
    file_name: '',
    file_url: '',
    file_size: undefined as number | undefined,
    mime_type: undefined as string | undefined,
    category_id: '',
    issue_date: '',
    expiry_date: '',
    is_confidential: false,
  });
  const [employeeId, setEmployeeId] = useState(defaultEmployeeId ?? '');
  const [inputMode, setInputMode] = useState<'upload' | 'url'>('upload');
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (error) {
      errorRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
  }, [error]);

  const mutation = useMutation({
    mutationFn: createDocument,
    onSuccess: () => {
      toast.success(t('documents.createSuccess'));
      onCreated();
    },
    onError: (err) => setError(getErrorMessage(err, t('documents.createFailed'))),
  });

  const handleFileUpload = async (file: File) => {
    setError('');
    if (file.size > MAX_UPLOAD_BYTES) {
      setError(t('approvals.fileTooLarge'));
      return;
    }
    setUploading(true);
    try {
      const uploaded = await uploadFile(file);
      setForm((f) => ({
        ...f,
        file_name: uploaded.file_name || f.file_name,
        file_url: uploaded.url,
        file_size: uploaded.size,
        mime_type: file.type || undefined,
        title: f.title || uploaded.file_name.replace(/\.[^.]+$/, ''),
      }));
    } catch (err) {
      setError(getErrorMessage(err, t('documents.uploadFailed')));
    } finally {
      setUploading(false);
    }
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const title = form.title.trim();
    const fileName = form.file_name.trim();
    const fileUrl = form.file_url.trim();
    if (!title || !fileName || !fileUrl) {
      setError(t('documents.requiredFields'));
      return;
    }
    if (form.issue_date && form.expiry_date && form.expiry_date < form.issue_date) {
      setError(t('documents.expiryBeforeIssue'));
      return;
    }
    setError('');
    mutation.mutate({
      ...form,
      title,
      description: form.description.trim() || undefined,
      file_name: fileName,
      file_url: fileUrl,
      is_confidential: canMarkConfidential ? form.is_confidential : false,
      employee_id: employeeId || undefined,
      category_id: form.category_id || undefined,
      issue_date: form.issue_date || undefined,
      expiry_date: form.expiry_date || undefined,
    });
  };

  return (
    <Modal
      open
      onClose={() => {
        if (!mutation.isPending && !uploading) {
          onClose();
        }
      }}
      title={t('documents.add')}
      maxWidth="max-w-xl"
      footer={
        <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            disabled={mutation.isPending || uploading}
            className="btn-secondary w-full sm:w-auto"
          >
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            form={formId}
            disabled={mutation.isPending || uploading}
            className="btn-primary w-full sm:w-auto"
          >
            {mutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
            {mutation.isPending ? t('common.creating') : t('documents.create')}
          </button>
        </div>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-5">
        {error && (
          <div
            ref={errorRef}
            role="alert"
            className="text-sm text-red-600 dark:text-red-300 bg-red-50 dark:bg-red-500/10 p-4 rounded-xl border border-red-100 dark:border-red-500/25"
          >
            {error}
          </div>
        )}

        {/* File upload first so uploading auto-fills the title cleanly */}
        <section className="rounded-xl border border-gray-100 dark:border-slate-800 p-4 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-xs font-bold text-gray-500 dark:text-slate-400 uppercase tracking-wider">{t('documents.fileInfo')}</h3>
            <div className="flex gap-1 bg-gray-100 dark:bg-slate-800 p-0.5 rounded-lg">
              <button
                type="button"
                aria-pressed={inputMode === 'upload'}
                onClick={() => setInputMode('upload')}
                className={`min-h-11 sm:min-h-8 flex items-center gap-1.5 px-3 sm:px-2.5 py-1 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  inputMode === 'upload'
                    ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                    : 'text-gray-500 dark:text-slate-400'
                }`}
              >
                <Upload className="w-3 h-3" aria-hidden="true" />
                {t('common.upload')}
              </button>
              <button
                type="button"
                aria-pressed={inputMode === 'url'}
                onClick={() => setInputMode('url')}
                className={`min-h-11 sm:min-h-8 flex items-center gap-1.5 px-3 sm:px-2.5 py-1 rounded-md text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                  inputMode === 'url'
                    ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                    : 'text-gray-500 dark:text-slate-400'
                }`}
              >
                <LinkIcon className="w-3 h-3" aria-hidden="true" />
                {t('documents.enterUrl')}
              </button>
            </div>
          </div>

          {inputMode === 'upload' ? (
            <div className="space-y-3">
              <input
                ref={fileInputRef}
                type="file"
                accept={ALLOWED_UPLOAD_ACCEPT}
                className="hidden"
                onChange={(e) => {
                  const picked = e.target.files?.[0];
                  e.currentTarget.value = '';
                  if (picked) void handleFileUpload(picked);
                }}
              />
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => fileInputRef.current?.click()}
                  disabled={uploading}
                  aria-busy={uploading}
                  className="btn-secondary flex-1 sm:flex-none"
                >
                  {uploading ? (
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  ) : (
                    <Upload className="w-4 h-4" aria-hidden="true" />
                  )}
                  {uploading ? t('common.uploading') : t('approvals.uploadFile')}
                </button>
                {form.file_url && (
                  <button
                    type="button"
                    onClick={() => setForm((f) => ({ ...f, file_url: '', file_name: '' }))}
                    aria-label={t('common.remove')}
                    title={t('common.remove')}
                    className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-lg text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/15 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    <X className="w-4 h-4" aria-hidden="true" />
                  </button>
                )}
              </div>
              {!form.file_url && (
                form.file_name ? (
                  <p className="text-sm text-gray-700 dark:text-slate-300 break-all">{form.file_name}</p>
                ) : (
                  <p className="text-xs text-gray-500 dark:text-slate-400">{t('approvals.uploadHint')}</p>
                )
              )}
              {form.file_url && (
                <FormField label={t('documents.fileName')} required>
                  {(aria) => (
                    <input
                      {...aria}
                      type="text"
                      value={form.file_name}
                      onChange={(e) => setForm(f => ({ ...f, file_name: e.target.value }))}
                      className="form-input"
                      required
                    />
                  )}
                </FormField>
              )}
            </div>
          ) : (
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <FormField label={t('documents.fileName')} required>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={form.file_name}
                    onChange={(e) => setForm(f => ({ ...f, file_name: e.target.value }))}
                    className="form-input"
                    required
                    // i18n-ok: filename example, not prose copy
                    placeholder="document.pdf"
                  />
                )}
              </FormField>
              <FormField label={t('documents.fileUrl')} required hint={t('documents.fileUrlHint')}>
                {(aria) => (
                  <input
                    {...aria}
                    type="text"
                    value={form.file_url}
                    onChange={(e) => setForm(f => ({ ...f, file_url: e.target.value }))}
                    className="form-input"
                    required
                    placeholder="/api/uploads/document.pdf"
                  />
                )}
              </FormField>
            </div>
          )}
        </section>

        <section className="rounded-xl border border-gray-100 dark:border-slate-800 p-4 space-y-4">
          <h3 className="text-xs font-bold text-gray-500 dark:text-slate-400 uppercase tracking-wider">{t('documents.details')}</h3>
          <FormField label={t('documents.cols.title')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={form.title}
                onChange={(e) => setForm(f => ({ ...f, title: e.target.value }))}
                className="form-input"
                placeholder={t('documents.titlePlaceholder')}
                required
              />
            )}
          </FormField>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            {canViewEmployees && (
              <FormField label={t('common.employee')}>
                {(aria) => (
                  <EmployeePicker
                    id={aria.id}
                    aria-describedby={aria['aria-describedby']}
                    value={employeeId}
                    onChange={(id) => setEmployeeId(id)}
                    isActive={null}
                    initialLabel={defaultEmployeeLabel}
                    placeholder={t('documents.companyWide')}
                  />
                )}
              </FormField>
            )}
            <FormField label={t('documents.cols.category')}>
              {(aria) => (
                <select
                  {...aria}
                  value={form.category_id}
                  onChange={(e) => setForm(f => ({ ...f, category_id: e.target.value }))}
                  className="form-input"
                >
                  <option value="">{t('documents.noCategory')}</option>
                  {categories?.map(c => (
                    <option key={c.id} value={c.id}>{c.name}</option>
                  ))}
                </select>
              )}
            </FormField>
          </div>

          <FormField label={t('common.description')}>
            {(aria) => (
              <textarea
                {...aria}
                value={form.description}
                onChange={(e) => setForm(f => ({ ...f, description: e.target.value }))}
                className="form-input"
                rows={2}
              />
            )}
          </FormField>

          <div className="grid grid-cols-2 gap-3 sm:gap-4">
            <FormField label={t('documents.cols.issueDate')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={form.issue_date}
                  onChange={(e) => setForm(f => ({ ...f, issue_date: e.target.value }))}
                  className="form-input w-full min-w-0 max-w-full"
                />
              )}
            </FormField>
            <FormField label={t('documents.expiryDate')}>
              {(aria) => (
                <input
                  {...aria}
                  type="date"
                  value={form.expiry_date}
                  min={form.issue_date || undefined}
                  onChange={(e) => setForm(f => ({ ...f, expiry_date: e.target.value }))}
                  className="form-input w-full min-w-0 max-w-full"
                />
              )}
            </FormField>
          </div>

          {canMarkConfidential && (
            <label className="min-h-11 sm:min-h-9 flex items-center gap-2.5 cursor-pointer pt-1">
              <input
                type="checkbox"
                checked={form.is_confidential}
                onChange={(e) => setForm(f => ({ ...f, is_confidential: e.target.checked }))}
                className="rounded border-gray-300 dark:border-slate-700 w-4 h-4 accent-[var(--accent-1)]"
              />
              <span className="text-sm font-medium text-gray-700 dark:text-slate-200">{t('documents.confidentialDoc')}</span>
            </label>
          )}
        </section>
      </form>
    </Modal>
  );
}
