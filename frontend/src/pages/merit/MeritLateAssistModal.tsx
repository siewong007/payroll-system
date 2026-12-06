import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { Check, Clock, Loader2 } from 'lucide-react';
import { Modal } from '@/components/ui/Modal';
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
      onClose={onClose}
      title={t('merit.lateAssistTitle', { month })}
      maxWidth="max-w-3xl"
      footer={
        <div className="flex justify-end">
          <button type="button" onClick={onClose} className="btn-secondary min-h-10">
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
              className="btn-primary !py-1.5 !px-3 text-xs shrink-0"
            >
              {bulkMutation.isPending && <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />}
              {t('merit.recordAll', { count: recordableRows.length })}
            </button>
          )}
        </div>

        {suggestionsQuery.isLoading ? (
          <div className="flex items-center justify-center py-8 text-sm text-[var(--muted-foreground)] gap-2">
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            {t('common.loading')}
          </div>
        ) : suggestionsQuery.isError ? (
          <div role="alert" className="rounded-xl border border-red-200 dark:border-red-900/50 bg-red-50 dark:bg-red-950/30 px-4 py-3 text-sm text-red-700 dark:text-red-300">
            {getErrorMessage(suggestionsQuery.error, t('merit.lateAssistLoadFailed'))}
          </div>
        ) : rows.length === 0 ? (
          <p className="text-sm text-[var(--muted-foreground)] py-6 text-center">
            {t('merit.lateAssistEmpty', { month })}
          </p>
        ) : (
          <div className="divide-y divide-[var(--border)] border border-[var(--border)] rounded-xl overflow-hidden">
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
                        <span className="inline-flex rounded-md bg-gray-100 dark:bg-slate-800 px-2 py-0.5 text-xs text-gray-700 dark:text-slate-300">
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
                      <span className="inline-flex items-center gap-1 rounded-full bg-green-50 dark:bg-emerald-500/15 px-2.5 py-1 text-xs font-medium text-green-700 dark:text-emerald-300">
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
                        className="btn-secondary min-h-9 !py-1.5 !px-3 text-xs disabled:opacity-50"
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
