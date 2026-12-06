import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Check, Clock, Loader2 } from 'lucide-react';
import { EmptyState } from '@/components/ui/EmptyState';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import {
  bulkRecordMeritEntries,
  getMeritLateSuggestions,
  recordMeritEntry,
  type MeritLateSuggestion,
} from '@/api/merit';
import { useToast } from '@/lib/toast';
import { formatDate, getErrorMessage } from '@/lib/utils';

interface MeritLateAssistModalProps {
  open: boolean;
  onClose: () => void;
  month: string;
}

export function MeritLateAssistModal({ open, onClose, month }: MeritLateAssistModalProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [recordingKey, setRecordingKey] = useState<string | null>(null);

  const suggestionsQuery = useQuery({
    queryKey: ['merit-late-suggestions', month],
    queryFn: () => getMeritLateSuggestions(month),
    enabled: open,
  });

  const recordMutation = useMutation({
    mutationFn: async (s: MeritLateSuggestion) => {
      if (!s.suggested_item_id) return;
      return recordMeritEntry({
        employee_id: s.employee_id,
        item_id: s.suggested_item_id,
        occurred_on: s.occurred_on,
        quantity: s.late_minutes,
        note: t('merit.lateMinutes', { minutes: s.late_minutes }),
      });
    },
    onSuccess: async () => {
      toast.success(t('merit.recorded'));
      await queryClient.invalidateQueries({ queryKey: ['merit-late-suggestions'] });
      await queryClient.invalidateQueries({ queryKey: ['merit-summary'] });
      await queryClient.invalidateQueries({ queryKey: ['merit-entries'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.recordFailed'))),
    onSettled: () => setRecordingKey(null),
  });

  const rows = suggestionsQuery.data ?? [];
  const recordableRows = rows.filter((s) => !s.already_recorded && s.suggested_item_id);

  const bulkMutation = useMutation({
    mutationFn: () =>
      bulkRecordMeritEntries(
        recordableRows.map((s) => ({
          employee_id: s.employee_id,
          item_id: s.suggested_item_id!,
          occurred_on: s.occurred_on,
          quantity: s.late_minutes,
          note: t('merit.lateMinutes', { minutes: s.late_minutes }),
        })),
      ),
    onSuccess: async (res) => {
      toast.success(
        t('merit.bulkRecorded', {
          count: res.created.length,
          skipped: res.skipped_duplicates,
        }),
      );
      await queryClient.invalidateQueries({ queryKey: ['merit-late-suggestions'] });
      await queryClient.invalidateQueries({ queryKey: ['merit-summary'] });
      await queryClient.invalidateQueries({ queryKey: ['merit-entries'] });
    },
    onError: (err) => toast.error(getErrorMessage(err, t('merit.recordFailed'))),
  });

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!recordMutation.isPending && !bulkMutation.isPending) onClose();
      }}
      title={t('merit.lateAssistTitle', { month })}
      maxWidth="max-w-3xl"
      footer={
        <div className="flex justify-end">
          <button
            type="button"
            disabled={recordMutation.isPending || bulkMutation.isPending}
            onClick={onClose}
            className="btn-secondary w-full sm:w-auto disabled:opacity-50"
          >
            {t('common.close')}
          </button>
        </div>
      }
    >
      <div className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <p className="text-sm text-[var(--muted-foreground)]">{t('merit.lateAssistBody')}</p>
          {recordableRows.length > 0 && (
            <button
              type="button"
              disabled={bulkMutation.isPending}
              onClick={() => bulkMutation.mutate()}
              className="btn-primary shrink-0 disabled:opacity-50"
            >
              {bulkMutation.isPending && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {t('merit.recordAll', { count: recordableRows.length })}
            </button>
          )}
        </div>

        {suggestionsQuery.isLoading ? (
          <div className="space-y-2 py-2" role="status" aria-label={t('common.loading')}>
            <Skeleton className="h-14 w-full rounded-xl" />
            <Skeleton className="h-14 w-full rounded-xl" />
            <Skeleton className="h-14 w-full rounded-xl" />
          </div>
        ) : suggestionsQuery.isError ? (
          <div role="alert" className="rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300">
            {getErrorMessage(suggestionsQuery.error, t('merit.lateAssistLoadFailed'))}
          </div>
        ) : rows.length === 0 ? (
          <EmptyState compact icon={Clock} title={t('merit.lateAssistEmpty', { month })} />
        ) : (
          <div className="surface-panel divide-y divide-[var(--border)] overflow-hidden">
            {rows.map((s) => {
              const rowKey = `${s.employee_id}:${s.check_in_at}`;
              const isRecording = recordingKey === rowKey && recordMutation.isPending;
              return (
                <div
                  key={rowKey}
                  className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 px-4 py-3 text-sm bg-[var(--card)]"
                >
                  <div className="min-w-0 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium text-[var(--foreground)]">{s.full_name}</span>
                      <span className="text-xs text-[var(--muted-foreground)] tabular-nums">
                        {s.employee_number}
                      </span>
                      {s.department && (
                        <span className="badge badge-neutral">
                          {s.department}
                        </span>
                      )}
                    </div>
                    <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--muted-foreground)]">
                      <span className="inline-flex items-center gap-1 tabular-nums">
                        <Clock className="w-3.5 h-3.5" aria-hidden="true" />
                        {formatDate(s.occurred_on)} · {t('merit.lateMinutes', { minutes: s.late_minutes })}
                      </span>
                      {s.suggested_points !== null && (
                        <span className="tabular-nums font-medium text-red-600 dark:text-red-400">
                          {s.suggested_points}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="shrink-0">
                    {s.already_recorded ? (
                      <span className="badge badge-success">
                        <Check className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('merit.alreadyRecorded')}
                      </span>
                    ) : !s.suggested_item_id ? (
                      <span className="text-xs text-[var(--muted-foreground)]">
                        {t('merit.noPerMinuteItem')}
                      </span>
                    ) : (
                      <button
                        type="button"
                        disabled={recordMutation.isPending}
                        onClick={() => {
                          setRecordingKey(rowKey);
                          recordMutation.mutate(s);
                        }}
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs disabled:opacity-50"
                      >
                        {isRecording && <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />}
                        {t('merit.recordLate')}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </Modal>
  );
}
