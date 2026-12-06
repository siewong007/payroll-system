import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery } from '@tanstack/react-query';
import { AlertTriangle, Building2, FileText, Search, User, X } from 'lucide-react';
import { getMyDocuments } from '@/api/portal';
import { AttachmentLink } from '@/components/ui/AttachmentPreview';
import { EmptyState } from '@/components/ui/EmptyState';
import { PageHeader } from '@/components/ui/PageHeader';
import { Skeleton } from '@/components/ui/Skeleton';
import { formatDate, getErrorMessage, todayLocalDate } from '@/lib/utils';
import { getStatusColor, getStatusLabel } from '@/pages/documents/documentUtils';

export function MyDocuments() {
  const { t } = useTranslation();
  const [search, setSearch] = useState('');
  const [scope, setScope] = useState<'all' | 'company' | 'personal'>('all');

  const { data: docs = [], isLoading, isError, error, refetch } = useQuery({
    queryKey: ['portal-documents'],
    queryFn: getMyDocuments,
  });

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return docs.filter((doc) => {
      if (scope === 'company' && doc.employee_id !== null) return false;
      if (scope === 'personal' && doc.employee_id === null) return false;
      if (!q) return true;
      return (
        doc.title.toLowerCase().includes(q) ||
        (doc.description?.toLowerCase().includes(q) ?? false) ||
        doc.file_name.toLowerCase().includes(q)
      );
    });
  }, [docs, scope, search]);

  const today = todayLocalDate();

  return (
    <div>
      <PageHeader
        title={t('documents.portalTitle')}
        subtitle={t('documents.portalSubtitle')}
      />

      <div className="flex flex-col sm:flex-row sm:items-center gap-3 mb-6">
        <div className="relative flex-1 max-w-md">
          <Search
            className="absolute left-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-500 dark:text-slate-400 pointer-events-none"
            aria-hidden="true"
          />
          <input
            type="text"
            placeholder={t('documents.searchDocuments')}
            aria-label={t('documents.searchDocuments')}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            className="form-input pl-10 pr-10 py-2"
          />
          {search && (
            <button
              type="button"
              onClick={() => setSearch('')}
              aria-label={t('common.clear')}
              className="absolute right-1.5 top-1/2 -translate-y-1/2 p-1.5 text-gray-400 hover:text-gray-600 dark:hover:text-slate-200 rounded"
            >
              <X className="w-4 h-4" aria-hidden="true" />
            </button>
          )}
        </div>

        <div className="inline-flex rounded-lg bg-gray-100 dark:bg-slate-800 p-1">
          {(['all', 'company', 'personal'] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              onClick={() => setScope(tab)}
              className={`px-3 py-1.5 rounded-md text-xs font-medium transition-colors ${
                scope === tab
                  ? 'bg-white dark:bg-slate-900 text-gray-900 dark:text-slate-100 shadow-sm'
                  : 'text-gray-600 dark:text-slate-400 hover:text-gray-900 dark:hover:text-slate-200'
              }`}
            >
              {tab === 'all'
                ? t('common.all')
                : tab === 'company'
                  ? t('documents.companyWide')
                  : t('documents.personalDocs')}
            </button>
          ))}
        </div>
      </div>

      {isLoading ? (
        <div className="space-y-3" role="status" aria-busy="true">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-20 w-full rounded-xl" />
          ))}
        </div>
      ) : isError ? (
        <div className="card">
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
        </div>
      ) : filtered.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={FileText}
            title={t('documents.portalEmpty')}
          />
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {filtered.map((doc) => {
            const isExpired = Boolean(doc.expiry_date && doc.expiry_date < today);
            return (
              <div key={doc.id} className="card flex flex-col justify-between gap-3">
                <div className="space-y-2">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        {doc.employee_id === null ? (
                          <Building2 className="w-4 h-4 text-[var(--accent-1)] shrink-0" aria-hidden="true" />
                        ) : (
                          <User className="w-4 h-4 text-gray-500 dark:text-slate-400 shrink-0" aria-hidden="true" />
                        )}
                        <h3 className="font-semibold text-sm text-gray-900 dark:text-slate-100 truncate">
                          {doc.title}
                        </h3>
                      </div>
                      {doc.description && (
                        <p className="text-xs text-gray-500 dark:text-slate-400 mt-1 line-clamp-2">
                          {doc.description}
                        </p>
                      )}
                    </div>
                    <span className={`inline-flex px-2 py-0.5 rounded-full text-xs font-medium shrink-0 ${getStatusColor(doc.status, doc.expiry_date)}`}>
                      {getStatusLabel(t, doc.status, doc.expiry_date)}
                    </span>
                  </div>

                  <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-gray-500 dark:text-slate-400 tabular-nums">
                    {doc.issue_date && (
                      <span>
                        {t('documents.cols.issueDate')}: {formatDate(doc.issue_date)}
                      </span>
                    )}
                    {doc.expiry_date && (
                      <span className={isExpired ? 'text-red-600 dark:text-red-400 font-medium inline-flex items-center gap-1' : ''}>
                        {isExpired && <AlertTriangle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />}
                        {t('documents.cols.expiry')}: {formatDate(doc.expiry_date)}
                      </span>
                    )}
                  </div>
                </div>

                <div className="pt-2 border-t border-gray-100 dark:border-slate-800 flex items-center justify-between gap-2">
                  <AttachmentLink
                    url={doc.file_url}
                    className="text-sm font-medium text-[var(--accent-1)] hover:underline truncate"
                  >
                    {doc.file_name}
                  </AttachmentLink>
                  {doc.file_size ? (
                    <span className="text-xs text-gray-400 dark:text-slate-500 tabular-nums shrink-0">
                      {(doc.file_size / 1024).toFixed(0)} KB
                    </span>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
