import { useState, useCallback, useEffect } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useNavigate } from 'react-router';
import { Upload, Download, CheckCircle, XCircle, AlertTriangle, FileSpreadsheet, Loader2 } from 'lucide-react';
import {
  downloadImportCredentialsCsv,
  downloadImportTemplate,
  validateImport,
  confirmImport,
} from '@/api/employees';
import { getJob } from '@/api/jobs';
import { triggerBlobDownload } from '@/lib/download';
import { getErrorMessage, translateServerMessage } from '@/lib/utils';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { PageHeader } from '@/components/ui/PageHeader';
import { EmptyState } from '@/components/ui/EmptyState';
import { useToast } from '@/lib/toast';
import type { ImportValidationResponse, ImportConfirmResponse } from '@/types';

type Step = 'upload' | 'preview' | 'confirm';
const MAX_IMPORT_BYTES = 20 * 1024 * 1024;

export function EmployeeImport() {
  const { t } = useTranslation();
  const toast = useToast();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [step, setStep] = useState<Step>('upload');
  const [file, setFile] = useState<File | null>(null);
  const [validation, setValidation] = useState<ImportValidationResponse | null>(null);
  const [skipInvalid, setSkipInvalid] = useState(true);
  const [result, setResult] = useState<ImportConfirmResponse | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [downloadingFormat, setDownloadingFormat] = useState<'csv' | 'xlsx' | null>(null);
  const [downloadingCreds, setDownloadingCreds] = useState(false);
  const [credentialsDownloaded, setCredentialsDownloaded] = useState(false);
  const [statusFilter, setStatusFilter] = useState<'all' | 'valid' | 'error' | 'duplicate'>('all');
  const isDesktop = useMediaQuery('(min-width: 768px)', true);

  const validateMutation = useMutation({
    mutationFn: validateImport,
    onSuccess: (data) => {
      setValidation(data);
      setStep('preview');
    },
  });

  // The confirm runs detached — whole-headcount imports cannot fit in a
  // request. Submit returns the job; this poll follows it to a terminal state.
  const [jobId, setJobId] = useState<string | null>(null);
  const [completedJobId, setCompletedJobId] = useState<string | null>(null);
  const [jobError, setJobError] = useState('');
  const confirmMutation = useMutation({
    mutationFn: confirmImport,
    onSuccess: (job) => {
      setJobError('');
      setCompletedJobId(null);
      setJobId(job.id);
    },
  });

  const {
    data: importJob,
    isError: isJobPollError,
    error: jobPollError,
    refetch: refetchJob,
  } = useQuery({
    queryKey: ['importJob', jobId],
    queryFn: () => getJob(jobId as string),
    enabled: jobId !== null,
    refetchInterval: (query) =>
      query.state.status !== 'error' &&
      (query.state.data?.status === 'pending' || query.state.data?.status === 'running')
        ? 1_000
        : false,
  });

  const importing =
    confirmMutation.isPending ||
    (jobId !== null &&
      importJob?.status !== 'succeeded' &&
      importJob?.status !== 'failed');

  useEffect(() => {
    if (!importJob) return;
    if (importJob.status === 'succeeded') {
      queryClient.invalidateQueries({ queryKey: ['employees'] });
      queryClient.invalidateQueries({ queryKey: ['employees-picker'] });
      setResult(importJob.result as ImportConfirmResponse);
      setCompletedJobId(importJob.id);
      setStep('confirm');
      setJobId(null);
    } else if (importJob.status === 'failed') {
      setJobError(
        importJob.error
          ? translateServerMessage(importJob.error)
          : t('employees.import.importFailed'),
      );
      setJobId(null);
    }
  }, [importJob, queryClient, t]);

  const handleDownloadTemplate = async (format: 'csv' | 'xlsx') => {
    setDownloadingFormat(format);
    try {
      const blob = await downloadImportTemplate(format);
      triggerBlobDownload(blob, `employee_import_template.${format}`);
    } catch (err) {
      toast.error(getErrorMessage(err, t('employees.import.templateDownloadFailed')));
    } finally {
      setDownloadingFormat(null);
    }
  };

  const handleFileSelect = useCallback((selectedFile: File) => {
    const validExts = ['.csv', '.xlsx', '.xls'];
    const dotIndex = selectedFile.name.lastIndexOf('.');
    const ext = dotIndex >= 0 ? selectedFile.name.substring(dotIndex).toLowerCase() : '';
    if (!validExts.includes(ext)) {
      toast.error(t('employees.import.invalidFile'));
      return;
    }
    if (selectedFile.size > MAX_IMPORT_BYTES) {
      toast.error(t('employees.import.fileTooLarge'));
      return;
    }
    setFile(selectedFile);
  }, [t, toast]);

  const handleDrop = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    setDragOver(false);
    if (e.dataTransfer.files.length > 0) {
      handleFileSelect(e.dataTransfer.files[0]);
    }
  }, [handleFileSelect]);

  const handleUpload = () => {
    if (file) {
      validateMutation.mutate(file);
    }
  };

  const handleConfirm = () => {
    if (validation) {
      confirmMutation.mutate({
        session_id: validation.session_id,
        skip_invalid: skipInvalid,
      });
    }
  };

  return (
    <div>
      <PageHeader
        title={t('employees.import.title')}
        breadcrumbs={[
          { label: t('nav.employees'), href: '/employees' },
          { label: t('employees.import.title') },
        ]}
      />

      {/* Steps indicator */}
      <ol className="flex flex-wrap items-center gap-2 mb-8">
        {(['upload', 'preview', 'confirm'] as Step[]).map((s, i) => {
          const currentIndex = ['upload', 'preview', 'confirm'].indexOf(step);
          const isCurrent = step === s;
          const isDone = i < currentIndex;
          return (
            <li key={s} className="flex items-center gap-2">
              <div
                aria-current={isCurrent ? 'step' : undefined}
                className={`w-7 h-7 rounded-md flex items-center justify-center text-xs font-semibold tabular-nums shrink-0 ${
                  isCurrent
                    ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                    : isDone
                    ? 'bg-emerald-50 text-emerald-700 border border-emerald-200 dark:bg-emerald-500/15 dark:text-emerald-300 dark:border-emerald-500/30'
                    : 'bg-[var(--surface-subtle)] text-[var(--muted-foreground)] border border-[var(--border)]'
                }`}
              >
                {i + 1}
              </div>
              <span
                className={`text-xs sm:text-sm ${
                  isCurrent
                    ? 'font-medium text-[var(--foreground)]'
                    : 'hidden sm:inline text-[var(--muted-foreground)]'
                }`}
              >
                {t(`employees.import.steps.${s}`)}
              </span>
              {i < 2 && <div className="w-5 sm:w-8 h-px bg-[var(--border)]" aria-hidden="true" />}
            </li>
          );
        })}
      </ol>

      {/* Step 1: Upload */}
      {step === 'upload' && (
        <div className="card">
          <div className="section-header">
            <h2 className="section-title">{t('employees.import.uploadTitle')}</h2>
          </div>

          {/* Template download */}
          <div className="bg-[var(--surface-subtle)] border border-[var(--border)] rounded-lg p-4 mb-6">
            <p className="text-sm text-[var(--foreground)] mb-3">
              {t('employees.import.templateHint')}
            </p>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                disabled={downloadingFormat !== null}
                onClick={() => handleDownloadTemplate('xlsx')}
                className="btn-secondary w-full sm:w-auto"
              >
                {downloadingFormat === 'xlsx' ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Download className="w-4 h-4" aria-hidden="true" />
                )}
                {t('employees.import.excelTemplate')}
              </button>
              <button
                type="button"
                disabled={downloadingFormat !== null}
                onClick={() => handleDownloadTemplate('csv')}
                className="btn-secondary w-full sm:w-auto"
              >
                {downloadingFormat === 'csv' ? (
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                ) : (
                  <Download className="w-4 h-4" aria-hidden="true" />
                )}
                {t('employees.import.csvTemplate')}
              </button>
            </div>
          </div>

          {/* Drop zone */}
          <div
            onDragOver={(e) => { e.preventDefault(); setDragOver(true); }}
            onDragLeave={() => setDragOver(false)}
            onDrop={handleDrop}
            className={`border-2 border-dashed rounded-lg p-8 text-center transition-colors ${
              dragOver
                ? 'border-[var(--accent-1)] bg-[var(--accent-soft)]'
                : 'border-[var(--border-strong)]'
            }`}
          >
            {file ? (
              <div className="flex flex-col items-center gap-3">
                <FileSpreadsheet className="w-12 h-12 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                <div>
                  <p className="font-medium text-[var(--foreground)] break-all">{file.name}</p>
                  <p className="text-sm text-[var(--muted-foreground)] tabular-nums">{(file.size / 1024).toFixed(1)} KB</p>
                </div>
                <button
                  type="button"
                  onClick={() => setFile(null)}
                  className="btn-ghost text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-500/10"
                >
                  {t('common.remove')}
                </button>
              </div>
            ) : (
              <label className="flex flex-col items-center gap-3 cursor-pointer py-2 focus-within:outline-none focus-within:ring-2 focus-within:ring-[var(--ring)] rounded-lg">
                <Upload className="w-12 h-12 text-[var(--subtle-foreground)]" aria-hidden="true" />
                <div>
                  <p className="text-[var(--muted-foreground)]">{t('employees.import.dropPrompt')}</p>
                  <span className="min-h-11 sm:min-h-0 inline-flex items-center mt-1 text-[var(--accent-1)] font-medium underline rounded px-2 py-0.5">
                    {t('employees.import.browse')}
                    <input
                      type="file"
                      accept=".csv,.xlsx,.xls"
                      className="sr-only"
                      onChange={(e) => {
                        const picked = e.target.files?.[0];
                        e.currentTarget.value = '';
                        if (picked) handleFileSelect(picked);
                      }}
                    />
                  </span>
                </div>
                <p className="text-xs text-[var(--muted-foreground)]">{t('employees.import.fileTypes')}</p>
              </label>
            )}
          </div>

          {validateMutation.isError && (
            <div role="alert" className="mt-4 p-3 bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 rounded-lg text-sm text-red-700 dark:text-red-300">
              {getErrorMessage(validateMutation.error, t('employees.import.validateFailed'))}
            </div>
          )}

          <div className="mt-6 flex justify-end">
            <button
              type="button"
              onClick={handleUpload}
              disabled={!file || validateMutation.isPending}
              className="btn-primary w-full sm:w-auto"
            >
              {validateMutation.isPending ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  {t('employees.import.validating')}
                </>
              ) : (
                t('employees.import.validateButton')
              )}
            </button>
          </div>
        </div>
      )}

      {/* Step 2: Preview */}
      {step === 'preview' && validation && (
        <div className="card">
          <div className="section-header">
            <h2 className="section-title">{t('employees.import.resultsTitle')}</h2>
          </div>

          {/* Summary (tappable filters) */}
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 mb-6">
            {(
              [
                {
                  key: 'all' as const,
                  count: validation.total_rows,
                  label: t('employees.import.totalRows'),
                  cardCls: 'bg-[var(--surface-subtle)] border-[var(--border)]',
                  numCls: 'text-[var(--foreground)]',
                  subCls: 'text-[var(--muted-foreground)]',
                },
                {
                  key: 'valid' as const,
                  count: validation.valid_rows,
                  label: t('employees.import.valid'),
                  cardCls: 'bg-emerald-50 border-emerald-200 dark:bg-emerald-500/15 dark:border-emerald-500/30',
                  numCls: 'text-emerald-700 dark:text-emerald-300',
                  subCls: 'text-emerald-600 dark:text-emerald-400',
                },
                {
                  key: 'error' as const,
                  count: validation.error_rows,
                  label: t('employees.import.errorsLabel'),
                  cardCls: 'bg-red-50 border-red-200 dark:bg-red-500/15 dark:border-red-500/30',
                  numCls: 'text-red-700 dark:text-red-300',
                  subCls: 'text-red-600 dark:text-red-400',
                },
                {
                  key: 'duplicate' as const,
                  count: validation.duplicate_rows,
                  label: t('employees.import.duplicates'),
                  cardCls: 'bg-amber-50 border-amber-200 dark:bg-amber-500/15 dark:border-amber-500/30',
                  numCls: 'text-amber-700 dark:text-amber-300',
                  subCls: 'text-amber-700 dark:text-amber-400',
                },
              ]
            ).map((tile) => {
              const active = statusFilter === tile.key;
              return (
                <button
                  key={tile.key}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setStatusFilter((prev) => (prev === tile.key ? 'all' : tile.key))}
                  className={`min-h-11 rounded-lg border p-3 text-center transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${tile.cardCls} ${
                    active ? 'ring-2 ring-[var(--accent-1)]' : 'opacity-85 hover:opacity-100'
                  }`}
                >
                  <p className={`text-2xl font-bold tabular-nums ${tile.numCls}`}>{tile.count}</p>
                  <p className={`text-xs ${tile.subCls}`}>{tile.label}</p>
                </button>
              );
            })}
          </div>

          {/* Row details */}
          <div className="border border-[var(--border)] rounded-lg overflow-hidden mb-6">
            {(() => {
              const filteredRows = statusFilter === 'all'
                ? validation.rows
                : validation.rows.filter((r) => r.status === statusFilter);
              if (filteredRows.length === 0) {
                return (
                  <EmptyState
                    compact
                    icon={FileSpreadsheet}
                    title={t('common.noResults')}
                    action={
                      statusFilter !== 'all' ? (
                        <button
                          type="button"
                          onClick={() => setStatusFilter('all')}
                          className="btn-secondary"
                        >
                          {t('ux.table.clearFilters')}
                        </button>
                      ) : undefined
                    }
                  />
                );
              }
              return isDesktop ? (
                <div className="max-h-96 overflow-auto">
                  <table className="data-table">
                    <thead className="sticky top-0 z-10">
                      <tr>
                        <th>{t('employees.import.colRow')}</th>
                        <th>{t('common.status')}</th>
                        <th>{t('employees.columns.employee')}</th>
                        <th>{t('common.details')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {filteredRows.map((row) => (
                        <tr key={row.row_number} className={
                          row.status === 'valid'
                            ? 'bg-emerald-50/50 dark:bg-emerald-500/5'
                            : row.status === 'duplicate'
                            ? 'bg-amber-50/50 dark:bg-amber-500/5'
                            : 'bg-red-50/50 dark:bg-red-500/5'
                        }>
                          <td className="text-[var(--muted-foreground)] tabular-nums">{row.row_number}</td>
                          <td>
                            {row.status === 'valid' && (
                              <>
                                <CheckCircle className="w-4 h-4 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                                <span className="sr-only">{t('employees.import.valid')}</span>
                              </>
                            )}
                            {row.status === 'error' && (
                              <>
                                <XCircle className="w-4 h-4 text-red-600 dark:text-red-400" aria-hidden="true" />
                                <span className="sr-only">{t('employees.import.errorsLabel')}</span>
                              </>
                            )}
                            {row.status === 'duplicate' && (
                              <>
                                <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                                <span className="sr-only">{t('employees.import.duplicates')}</span>
                              </>
                            )}
                          </td>
                          <td>
                            <div className="font-medium text-[var(--foreground)]">{row.data?.full_name || '\u2014'}</div>
                            <div className="text-xs text-[var(--muted-foreground)] tabular-nums">{row.data?.employee_number || '\u2014'}</div>
                          </td>
                          <td>
                            {row.errors.length > 0 ? (
                              <ul className="text-xs space-y-0.5">
                                {row.errors.map((err, i) => (
                                  <li key={i} className="text-red-600 dark:text-red-400">
                                    <span className="font-medium">{err.field}</span>: {err.message}
                                  </li>
                                ))}
                              </ul>
                            ) : (
                              <span className="text-xs text-emerald-600 dark:text-emerald-400">{t('employees.import.readyToImport')}</span>
                            )}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <div className="max-h-96 overflow-y-auto divide-y divide-[var(--border)]">
                  {filteredRows.map((row) => (
                    <div
                      key={row.row_number}
                      className={`p-3 space-y-1.5 ${
                        row.status === 'valid'
                          ? 'bg-emerald-50/40 dark:bg-emerald-500/5'
                          : row.status === 'duplicate'
                            ? 'bg-amber-50/40 dark:bg-amber-500/5'
                            : 'bg-red-50/40 dark:bg-red-500/5'
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                          <span className="font-medium text-sm text-[var(--foreground)] break-words">
                            {row.data?.full_name || '\u2014'}
                          </span>
                          <span className="ml-2 text-xs text-[var(--muted-foreground)] tabular-nums">
                            #{row.row_number} · {row.data?.employee_number || '\u2014'}
                          </span>
                        </div>
                        <span className="shrink-0">
                          {row.status === 'valid' && (
                            <CheckCircle className="w-4 h-4 text-emerald-600 dark:text-emerald-400" aria-label={t('employees.import.valid')} />
                          )}
                          {row.status === 'error' && (
                            <XCircle className="w-4 h-4 text-red-600 dark:text-red-400" aria-label={t('employees.import.errorsLabel')} />
                          )}
                          {row.status === 'duplicate' && (
                            <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400" aria-label={t('employees.import.duplicates')} />
                          )}
                        </span>
                      </div>
                      {row.errors.length > 0 ? (
                        <ul className="text-xs space-y-0.5">
                          {row.errors.map((err, i) => (
                            <li key={i} className="text-red-600 dark:text-red-400 break-words">
                              <span className="font-medium">{err.field}</span>: {err.message}
                            </li>
                          ))}
                        </ul>
                      ) : (
                        <p className="text-xs text-emerald-600 dark:text-emerald-400">{t('employees.import.readyToImport')}</p>
                      )}
                    </div>
                  ))}
                </div>
              );
            })()}
          </div>

          {/* Options */}
          {(validation.error_rows > 0 || validation.duplicate_rows > 0) && (
            <label className="min-h-11 sm:min-h-9 flex items-center gap-2 mb-4 text-sm text-[var(--foreground)] cursor-pointer">
              <input
                type="checkbox"
                checked={skipInvalid}
                onChange={(e) => setSkipInvalid(e.target.checked)}
                className="h-4 w-4 rounded border-[var(--border-strong)] accent-[var(--accent-1)]"
              />
              <span>{t('employees.import.skipInvalid', { count: validation.valid_rows })}</span>
            </label>
          )}

          {isJobPollError && (
            <div role="alert" className="mb-4 p-3 bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 rounded-lg text-sm text-red-700 dark:text-red-300 flex flex-wrap items-center justify-between gap-2">
              <span>{getErrorMessage(jobPollError, t('employees.import.importFailed'))}</span>
              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={() => setJobId(null)}
                  className="btn-ghost text-red-700 dark:text-red-300 hover:bg-red-100/70 dark:hover:bg-red-500/20"
                >
                  {t('common.cancel')}
                </button>
                <button
                  type="button"
                  onClick={() => refetchJob()}
                  className="btn-secondary"
                >
                  {t('common.retry')}
                </button>
              </div>
            </div>
          )}

          {(confirmMutation.isError || jobError) && (
            <div role="alert" className="mb-4 p-3 bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 rounded-lg text-sm text-red-700 dark:text-red-300">
              {jobError || getErrorMessage(confirmMutation.error, t('employees.import.importFailed'))}
            </div>
          )}

          <div className="flex flex-col-reverse sm:flex-row justify-between gap-3">
            <button
              type="button"
              disabled={importing || jobId !== null}
              onClick={() => {
                setStep('upload');
                setValidation(null);
                setFile(null);
                setJobId(null);
                setCompletedJobId(null);
                setJobError('');
                confirmMutation.reset();
                validateMutation.reset();
              }}
              className="btn-secondary w-full sm:w-auto disabled:opacity-50"
            >
              {t('employees.import.backToUpload')}
            </button>
            <button
              type="button"
              onClick={handleConfirm}
              disabled={validation.valid_rows === 0 || importing}
              className="btn-primary w-full sm:w-auto"
            >
              {importing ? (
                <>
                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                  {t('employees.import.importing')}
                </>
              ) : (
                t('employees.import.importButton', { count: skipInvalid ? validation.valid_rows : validation.total_rows })
              )}
            </button>
          </div>
        </div>
      )}

      {/* Step 3: Results */}
      {step === 'confirm' && result && (
        <div className="card text-center py-6">
          <CheckCircle className="w-16 h-16 text-emerald-600 dark:text-emerald-400 mx-auto mb-4" aria-hidden="true" />
          <h2 className="text-xl font-semibold text-[var(--foreground)] mb-2">{t('employees.import.completeTitle')}</h2>
          <p className="text-[var(--muted-foreground)] mb-6 tabular-nums">
            <Trans
              i18nKey="employees.import.completeBody"
              values={{ count: result.imported_count }}
              components={{ b: <span className="font-bold text-emerald-700 dark:text-emerald-300" /> }}
            />
            {result.skipped_count > 0 && (
              <> <span className="text-amber-700 dark:text-amber-300">{t('employees.import.skippedRows', { count: result.skipped_count })}</span></>
            )}
          </p>

          {result.errors.length > 0 && (
            <div className="mb-6 text-left">
              <h3 className="text-sm font-medium text-red-700 dark:text-red-300 mb-2">{t('employees.import.failedRows')}</h3>
              <div className="bg-red-50 dark:bg-red-500/10 border border-red-200 dark:border-red-500/30 rounded-lg p-3 text-sm text-red-700 dark:text-red-300 max-h-40 overflow-auto">
                {result.errors.map((row) => (
                  <div key={row.row_number} className="mb-1 tabular-nums">
                    {t('employees.import.rowError', { row: row.row_number, errors: row.errors.map(e => `${e.field}: ${e.message}`).join(', ') })}
                  </div>
                ))}
              </div>
            </div>
          )}

          <div className="flex flex-wrap justify-center gap-3">
            {result.credentials_available && completedJobId && !credentialsDownloaded && (
              <button
                type="button"
                disabled={downloadingCreds}
                onClick={async () => {
                  setDownloadingCreds(true);
                  try {
                    await downloadImportCredentialsCsv(completedJobId);
                    setCredentialsDownloaded(true);
                    toast.success(t('employees.import.credentialsDownloaded'));
                  } catch (err) {
                    toast.error(getErrorMessage(err));
                  } finally {
                    setDownloadingCreds(false);
                  }
                }}
                className="btn-secondary w-full sm:w-auto"
              >
                <Download className="w-4 h-4" aria-hidden="true" />
                {downloadingCreds
                  ? t('common.exporting')
                  : t('employees.import.downloadCredentials')}
              </button>
            )}
            <button
              type="button"
              onClick={() => navigate('/employees')}
              className="btn-primary w-full sm:w-auto"
            >
              {t('employees.import.viewEmployees')}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
