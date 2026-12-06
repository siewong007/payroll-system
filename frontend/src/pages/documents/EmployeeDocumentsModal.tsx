import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { keepPreviousData, useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, ChevronLeft, ChevronRight, FileText, Loader2, Lock, Pencil, Plus, Search, Trash2, X } from 'lucide-react';
import { getDocuments, getDocumentCategories, deleteDocument } from '@/api/documents';
import { AttachmentLink } from '@/components/ui/AttachmentPreview';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import { useConfirm } from '@/lib/confirm';
import { useToast } from '@/lib/toast';
import { formatDate, getErrorMessage, todayLocalDate } from '@/lib/utils';
import type { Document } from '@/types';
import { CreateDocumentModal } from './CreateDocumentModal';
import { type DocsTarget, PER_PAGE, getStatusColor, getStatusLabel } from './documentUtils';

export function EmployeeDocumentsModal({
  target,
  canManageDocs,
  canMarkConfidential,
  onClose,
}: {
  target: DocsTarget;
  canManageDocs: boolean;
  canMarkConfidential: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const queryClient = useQueryClient();
  const [showCreate, setShowCreate] = useState(false);
  const [editingDoc, setEditingDoc] = useState<Document | null>(null);
  const [docSearch, setDocSearch] = useState('');
  const [debouncedDocSearch, setDebouncedDocSearch] = useState('');
  const [page, setPage] = useState(1);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedDocSearch(docSearch.trim()), 250);
    return () => window.clearTimeout(timer);
  }, [docSearch]);

  const isCompanyWide = target.type === 'company';

  const { data, isLoading, isError, error, refetch } = useQuery({
    queryKey: [
      'documents',
      isCompanyWide
        ? { companyWide: true, search: debouncedDocSearch, page }
        : { employee_id: target.id, search: debouncedDocSearch, page },
    ],
    queryFn: () =>
      isCompanyWide
        ? getDocuments({
            company_wide: true,
            search: debouncedDocSearch || undefined,
            page,
            per_page: PER_PAGE,
          })
        : getDocuments({
            employee_id: target.id,
            search: debouncedDocSearch || undefined,
            page,
            per_page: PER_PAGE,
          }),
    placeholderData: keepPreviousData,
  });

  const rows = data?.data ?? [];

  const totalCount = data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(totalCount / PER_PAGE));

  const { data: categories } = useQuery({
    queryKey: ['document-categories'],
    queryFn: () => getDocumentCategories(),
  });

  const deleteMutation = useMutation({
    mutationFn: deleteDocument,
    onMutate: (id) => setDeletingId(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['documents'] });
      toast.success(t('documents.deleteSuccess'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('documents.deleteFailed'))),
    onSettled: () => setDeletingId(null),
  });

  const categoryMap = new Map(categories?.map(c => [c.id, c.name]) ?? []);

  const dialogTitle = isCompanyWide
    ? t('documents.companyWideTitle')
    : `${target.name} (${target.number})`;

  const today = todayLocalDate();

  return (
    <>
      <Modal
        open
        onClose={onClose}
        title={dialogTitle}
        maxWidth="max-w-4xl"
        footer={
          <div className="flex flex-col sm:flex-row sm:flex-wrap sm:items-center sm:justify-between gap-3">
            <span className="text-sm text-gray-500 dark:text-slate-400 tabular-nums">
              {totalCount > 0 ? t('documents.count', { count: totalCount }) : ''}
            </span>
            <div className="flex flex-wrap items-center gap-2">
              {totalCount > PER_PAGE && (
                <div className="flex items-center gap-2 mr-2">
                  <button
                    type="button"
                    onClick={() => setPage((p) => Math.max(1, p - 1))}
                    disabled={page <= 1}
                    className="min-h-11 min-w-11 md:min-h-8 md:min-w-8 flex items-center justify-center rounded-lg border border-gray-200 dark:border-slate-700 disabled:opacity-40 hover:bg-white dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    aria-label={t('common.previousPage')}
                  >
                    <ChevronLeft className="w-4 h-4" aria-hidden="true" />
                  </button>
                  <span className="text-sm text-gray-500 dark:text-slate-400 tabular-nums">{t('common.pageOf', { page, total: totalPages })}</span>
                  <button
                    type="button"
                    onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
                    disabled={page >= totalPages}
                    className="min-h-11 min-w-11 md:min-h-8 md:min-w-8 flex items-center justify-center rounded-lg border border-gray-200 dark:border-slate-700 disabled:opacity-40 hover:bg-white dark:hover:bg-slate-800 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                    aria-label={t('common.nextPage')}
                  >
                    <ChevronRight className="w-4 h-4" aria-hidden="true" />
                  </button>
                </div>
              )}
              {canManageDocs && (
                <button
                  type="button"
                  onClick={() => setShowCreate(true)}
                  className="btn-primary w-full sm:w-auto min-h-11 sm:!min-h-9 !py-2"
                >
                  <Plus className="w-3.5 h-3.5" aria-hidden="true" />
                  {t('documents.add')}
                </button>
              )}
            </div>
          </div>
        }
      >
        <div>
          <div className="relative mb-4">
            <Search
              className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-400 pointer-events-none"
              aria-hidden="true"
            />
            <input
              type="text"
              value={docSearch}
              onChange={(e) => {
                setDocSearch(e.target.value);
                setPage(1);
              }}
              placeholder={t('documents.searchDocuments')}
              aria-label={t('documents.searchDocuments')}
              className="form-input pl-9 pr-9 py-2"
            />
            {docSearch && (
              <button
                type="button"
                onClick={() => {
                  setDocSearch('');
                  setPage(1);
                }}
                aria-label={t('common.clear')}
                className="absolute right-2 top-1/2 -translate-y-1/2 p-1 text-gray-400 hover:text-gray-600"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            )}
          </div>
          {isLoading ? (
            <div
              role="status"
              aria-busy="true"
              aria-label={t('common.loading')}
              className="space-y-3 py-2"
            >
              {[0, 1, 2].map((i) => (
                <Skeleton key={i} className="h-16 w-full rounded-xl" />
              ))}
            </div>
          ) : isError ? (
            <EmptyState
              icon={AlertTriangle}
              title={t('documents.loadFailed')}
              description={getErrorMessage(error, t('documents.loadFailed'))}
              action={
                <button type="button" onClick={() => refetch()} className="btn-primary">
                  {t('common.retry')}
                </button>
              }
            />
          ) : rows.length === 0 ? (
            <EmptyState
              compact
              icon={FileText}
              title={isCompanyWide ? t('documents.emptyCompanyWide') : t('documents.emptyForEmployee')}
              action={
                canManageDocs ? (
                  <button type="button" onClick={() => setShowCreate(true)} className="btn-secondary">
                    <Plus className="w-4 h-4" aria-hidden="true" />
                    {t('documents.add')}
                  </button>
                ) : undefined
              }
            />
          ) : (
            <>
              <div className="md:hidden space-y-3">
                {rows.map((doc) => (
                  <div
                    key={doc.id}
                    className="rounded-xl border border-gray-200 dark:border-slate-800 bg-gray-50/70 dark:bg-slate-800/40 p-4 space-y-2.5"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5">
                          <span className="font-semibold text-sm text-gray-900 dark:text-slate-100 break-words">{doc.title}</span>
                          {doc.is_confidential && (
                            <Lock className="w-3.5 h-3.5 text-amber-500 shrink-0" aria-label={t('documents.confidential')} />
                          )}
                        </div>
                        {doc.description && (
                          <p className="text-xs text-gray-500 dark:text-slate-400 mt-0.5 line-clamp-2">{doc.description}</p>
                        )}
                      </div>
                      <span className={`inline-flex px-2 py-1 rounded-full text-xs font-medium whitespace-nowrap shrink-0 ${getStatusColor(doc.status, doc.expiry_date)}`}>
                        {getStatusLabel(t, doc.status, doc.expiry_date)}
                      </span>
                    </div>
                    <div className="grid grid-cols-2 gap-2 text-xs text-gray-600 dark:text-slate-300">
                      <div>
                        <span className="text-gray-500 dark:text-slate-400">{t('documents.cols.category')}: </span>
                        {doc.category_id ? categoryMap.get(doc.category_id) ?? '\u2014' : '\u2014'}
                      </div>
                      <div className="tabular-nums">
                        <span className="text-gray-500 dark:text-slate-400">{t('documents.cols.issueDate')}: </span>
                        {doc.issue_date ? formatDate(doc.issue_date) : '\u2014'}
                      </div>
                      <div className="tabular-nums col-span-2">
                        <span className="text-gray-500 dark:text-slate-400">{t('documents.cols.expiry')}: </span>
                        {doc.expiry_date ? formatDate(doc.expiry_date) : '\u2014'}
                      </div>
                    </div>
                    <div className="flex items-center justify-between gap-2 pt-2 border-t border-gray-200/70 dark:border-slate-700/70">
                      <AttachmentLink
                        url={doc.file_url}
                        className="min-h-11 sm:min-h-0 flex items-center text-sm text-gray-900 dark:text-slate-100 hover:underline truncate min-w-0"
                      >
                        <span className="truncate">{doc.file_name}</span>
                      </AttachmentLink>
                      {canManageDocs && (
                        <div className="flex items-center gap-1 shrink-0">
                          <button
                            type="button"
                            onClick={() => setEditingDoc(doc)}
                            aria-label={t('common.edit')}
                            title={t('common.edit')}
                            className="min-h-11 min-w-11 shrink-0 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-[var(--accent-1)] rounded-lg hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                          >
                            <Pencil className="w-4 h-4" aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            disabled={deletingId === doc.id && deleteMutation.isPending}
                            onClick={async () => {
                              const ok = await confirmDialog({
                                description: t('documents.deleteConfirm'),
                                variant: 'danger',
                              });
                              if (ok) deleteMutation.mutate(doc.id);
                            }}
                            aria-label={t('common.deleteName', { name: doc.title })}
                            title={t('common.deleteName', { name: doc.title })}
                            className="min-h-11 min-w-11 shrink-0 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-400 rounded-lg hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                          >
                            {deletingId === doc.id && deleteMutation.isPending ? (
                              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                            ) : (
                              <Trash2 className="w-4 h-4" aria-hidden="true" />
                            )}
                          </button>
                        </div>
                      )}
                    </div>
                  </div>
                ))}
              </div>
              <div className="hidden md:block overflow-x-auto -mx-6">
                <table className="w-full">
                  <thead className="bg-gray-50 dark:bg-slate-800/70 border-b border-gray-200 dark:border-slate-800">
                    <tr>
                      <th className="text-left px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase">{t('documents.cols.title')}</th>
                      <th className="text-left px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase">{t('documents.cols.category')}</th>
                      <th className="text-left px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase">{t('documents.cols.file')}</th>
                      <th className="text-left px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('documents.cols.issueDate')}</th>
                      <th className="text-left px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase whitespace-nowrap">{t('documents.cols.expiry')}</th>
                      <th className="text-center px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase">{t('common.status')}</th>
                      {canManageDocs && (
                        <th className="text-center px-6 py-3 text-xs font-medium text-gray-500 dark:text-slate-400 uppercase w-16">
                          <span className="sr-only">{t('common.actions')}</span>
                        </th>
                      )}
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-gray-100 dark:divide-slate-800">
                    {rows.map((doc) => (
                      <tr key={doc.id} className="hover:bg-gray-50 dark:hover:bg-slate-800/50 transition-colors">
                        <td className="px-6 py-3">
                          <div className="flex items-center gap-2">
                            <span className="font-medium text-sm text-gray-900 dark:text-slate-100">{doc.title}</span>
                            {doc.is_confidential && (
                              <Lock className="w-3.5 h-3.5 text-amber-500 shrink-0" aria-label={t('documents.confidential')} />
                            )}
                          </div>
                          {doc.description && (
                            <div className="text-xs text-gray-500 dark:text-slate-400 mt-0.5 truncate max-w-xs">{doc.description}</div>
                          )}
                        </td>
                        <td className="px-6 py-3 text-sm text-gray-600 dark:text-slate-300">
                          {doc.category_id ? categoryMap.get(doc.category_id) ?? '\u2014' : '\u2014'}
                        </td>
                        <td className="px-6 py-3">
                          <AttachmentLink
                            url={doc.file_url}
                            className="text-sm text-gray-900 dark:text-slate-100 hover:text-black dark:hover:text-white hover:underline"
                          >
                            {doc.file_name}
                          </AttachmentLink>
                          {doc.file_size && (
                            <div className="text-xs text-gray-500 dark:text-slate-400 tabular-nums">{(doc.file_size / 1024).toFixed(0)} KB</div>
                          )}
                        </td>
                        <td className="px-6 py-3 text-sm text-gray-600 dark:text-slate-300 whitespace-nowrap tabular-nums">
                          {doc.issue_date ? formatDate(doc.issue_date) : '\u2014'}
                        </td>
                        <td className="px-6 py-3 text-sm text-gray-600 dark:text-slate-300 whitespace-nowrap tabular-nums">
                          {doc.expiry_date ? (
                            <span className="inline-flex items-center gap-1">
                              {doc.expiry_date < today && <AlertTriangle className="w-3.5 h-3.5 text-red-500 dark:text-red-400 shrink-0" aria-hidden="true" />}
                              {formatDate(doc.expiry_date)}
                            </span>
                          ) : '\u2014'}
                        </td>
                        <td className="px-6 py-3 text-center">
                          <span className={`inline-flex px-2 py-1 rounded-full text-xs font-medium whitespace-nowrap ${getStatusColor(doc.status, doc.expiry_date)}`}>
                            {getStatusLabel(t, doc.status, doc.expiry_date)}
                          </span>
                        </td>
                        {canManageDocs && (
                          <td className="px-6 py-3 text-center">
                            <div className="inline-flex items-center gap-1">
                              <button
                                type="button"
                                onClick={() => setEditingDoc(doc)}
                                aria-label={t('common.edit')}
                                title={t('common.edit')}
                                className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-[var(--accent-1)] rounded-lg hover:bg-gray-100 dark:hover:bg-slate-800 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                              >
                                <Pencil className="w-4 h-4" aria-hidden="true" />
                              </button>
                              <button
                                type="button"
                                disabled={deletingId === doc.id && deleteMutation.isPending}
                                onClick={async () => {
                                  const ok = await confirmDialog({
                                    description: t('documents.deleteConfirm'),
                                    variant: 'danger',
                                  });
                                  if (ok) deleteMutation.mutate(doc.id);
                                }}
                                aria-label={t('common.deleteName', { name: doc.title })}
                                title={t('common.deleteName', { name: doc.title })}
                                className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 inline-flex items-center justify-center text-gray-500 dark:text-slate-400 hover:text-red-600 dark:hover:text-red-400 rounded-lg hover:bg-red-50 dark:hover:bg-red-500/15 disabled:opacity-50 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                              >
                                {deletingId === doc.id && deleteMutation.isPending ? (
                                  <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                                ) : (
                                  <Trash2 className="w-4 h-4" aria-hidden="true" />
                                )}
                              </button>
                            </div>
                          </td>
                        )}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </div>
      </Modal>

      {/* Nested Create / Edit Modal */}
      {(showCreate || editingDoc) && canManageDocs && (
        <CreateDocumentModal
          defaultEmployeeId={isCompanyWide ? '' : target.id}
          defaultEmployeeLabel={isCompanyWide ? undefined : `${target.name} (${target.number})`}
          editingDocument={editingDoc ?? undefined}
          canMarkConfidential={canMarkConfidential}
          onClose={() => {
            setShowCreate(false);
            setEditingDoc(null);
          }}
          onCreated={() => {
            setShowCreate(false);
            setEditingDoc(null);
            queryClient.invalidateQueries({ queryKey: ['documents'] });
          }}
        />
      )}
    </>
  );
}
