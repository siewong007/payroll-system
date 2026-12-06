import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { ArrowLeftRight, CheckCircle, Loader2, Send, XCircle } from 'lucide-react';
import {
  cancelShiftSwap,
  createShiftSwap,
  getPortalColleagues,
  listMyShiftSwaps,
  peerRespondShiftSwap,
} from '@/api/portal';
import { FormField } from '@/components/ui/FormField';
import { useAuth } from '@/context/AuthContext';
import { useToast } from '@/lib/toast';
import { getErrorMessage, todayLocalDate } from '@/lib/utils';

export function PortalShiftSwapsCard() {
  const { t } = useTranslation();
  const toast = useToast();
  const queryClient = useQueryClient();
  const { user } = useAuth();
  const myEmployeeId = user?.employee_id ?? '';
  const today = todayLocalDate();

  const [targetEmployeeId, setTargetEmployeeId] = useState('');
  const [requesterWorkDate, setRequesterWorkDate] = useState(today);
  const [targetWorkDate, setTargetWorkDate] = useState(today);
  const [reason, setReason] = useState('');

  const swapsQuery = useQuery({
    queryKey: ['portal-shift-swaps'],
    queryFn: listMyShiftSwaps,
  });

  const colleaguesQuery = useQuery({
    queryKey: ['portal-colleagues'],
    queryFn: getPortalColleagues,
  });

  const createM = useMutation({
    mutationFn: createShiftSwap,
    onSuccess: () => {
      setTargetEmployeeId('');
      setReason('');
      void queryClient.invalidateQueries({ queryKey: ['portal-shift-swaps'] });
      toast.success(t('portal.myAttendance.swaps.created'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const peerM = useMutation({
    mutationFn: ({ id, accept }: { id: string; accept: boolean }) =>
      peerRespondShiftSwap(id, { accept }),
    onSuccess: (_data, vars) => {
      void queryClient.invalidateQueries({ queryKey: ['portal-shift-swaps'] });
      toast.success(
        t(vars.accept ? 'portal.myAttendance.swaps.peerAccepted' : 'portal.myAttendance.swaps.peerDeclined'),
      );
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const cancelM = useMutation({
    mutationFn: cancelShiftSwap,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['portal-shift-swaps'] });
      toast.success(t('portal.myAttendance.swaps.cancelled'));
    },
    onError: (err) => toast.error(getErrorMessage(err, t('common.error'))),
  });

  const swaps = swapsQuery.data ?? [];
  const colleagues = colleaguesQuery.data ?? [];

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!targetEmployeeId) return;
    createM.mutate({
      target_employee_id: targetEmployeeId,
      requester_work_date: requesterWorkDate,
      target_work_date: targetWorkDate,
      reason: reason.trim() || undefined,
    });
  };

  return (
    <section className="card space-y-4" aria-labelledby="portal-shift-swaps-heading">
      <div className="flex items-center gap-2">
        <ArrowLeftRight className="w-4 h-4 text-[var(--accent-1)]" aria-hidden="true" />
        <div>
          <h2 id="portal-shift-swaps-heading" className="font-semibold text-sm text-[var(--foreground)]">
            {t('portal.myAttendance.swaps.title')}
          </h2>
          <p className="text-xs text-[var(--muted-foreground)]">
            {t('portal.myAttendance.swaps.subtitle')}
          </p>
        </div>
      </div>

      <form
        onSubmit={handleSubmit}
        className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 items-end p-3 rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)]"
      >
        <FormField label={t('portal.myAttendance.swaps.colleague')} required>
          {(aria) => (
            <select
              {...aria}
              value={targetEmployeeId}
              onChange={(e) => setTargetEmployeeId(e.target.value)}
              required
              className="form-input text-sm"
            >
              <option value="">{t('common.select')}</option>
              {colleagues.map((col) => (
                <option key={col.id} value={col.id}>
                  {col.full_name} ({col.employee_number})
                  {col.department ? ` · ${col.department}` : ''}
                </option>
              ))}
            </select>
          )}
        </FormField>

        <FormField label={t('portal.myAttendance.swaps.myShiftDate')} required>
          {(aria) => (
            <input
              {...aria}
              type="date"
              min={today}
              value={requesterWorkDate}
              onChange={(e) => setRequesterWorkDate(e.target.value)}
              required
              className="form-input text-sm tabular-nums"
            />
          )}
        </FormField>

        <FormField label={t('portal.myAttendance.swaps.peerShiftDate')} required>
          {(aria) => (
            <input
              {...aria}
              type="date"
              min={today}
              value={targetWorkDate}
              onChange={(e) => setTargetWorkDate(e.target.value)}
              required
              className="form-input text-sm tabular-nums"
            />
          )}
        </FormField>

        <FormField label={t('common.reason')}>
          {(aria) => (
            <input
              {...aria}
              type="text"
              maxLength={500}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              placeholder={t('portal.myAttendance.swaps.reasonPlaceholder')}
              className="form-input text-sm"
            />
          )}
        </FormField>

        <div className="sm:col-span-2 lg:col-span-4 flex justify-end">
          <button
            type="submit"
            disabled={!targetEmployeeId || createM.isPending}
            className="btn-primary !py-2 text-xs"
          >
            {createM.isPending ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Send className="w-3.5 h-3.5" aria-hidden="true" />
            )}
            {t('portal.myAttendance.swaps.submitButton')}
          </button>
        </div>
      </form>

      {swaps.length > 0 && (
        <div className="divide-y divide-[var(--border)]">
          {swaps.map((sw) => {
            const isPeer = sw.target_employee_id === myEmployeeId;
            const isRequester = sw.requester_employee_id === myEmployeeId;
            return (
              <div key={sw.id} className="py-3 flex flex-col sm:flex-row sm:items-center justify-between gap-2 text-xs">
                <div className="space-y-0.5 min-w-0">
                  <div className="font-medium text-[var(--foreground)]">
                    {sw.requester_name || sw.requester_employee_id} ({sw.requester_work_date}) ↔{' '}
                    {sw.target_name || sw.target_employee_id} ({sw.target_work_date})
                  </div>
                  <div className="flex flex-wrap items-center gap-2 text-[var(--muted-foreground)]">
                    <span className="rounded-full bg-[var(--surface-subtle)] border border-[var(--border)] px-2 py-0.5 font-medium text-[var(--foreground)]">
                      {t(`portal.myAttendance.swaps.statuses.${sw.status}`, { defaultValue: sw.status })}
                    </span>
                    {sw.reason && <span>{sw.reason}</span>}
                    {sw.review_notes && <span>· {sw.review_notes}</span>}
                  </div>
                </div>
                <div className="flex items-center gap-2 shrink-0">
                  {isPeer && sw.status === 'pending_peer' && (
                    <>
                      <button
                        type="button"
                        disabled={peerM.isPending}
                        onClick={() => peerM.mutate({ id: sw.id, accept: false })}
                        className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs text-red-600 dark:text-red-400"
                      >
                        <XCircle className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('portal.myAttendance.swaps.decline')}
                      </button>
                      <button
                        type="button"
                        disabled={peerM.isPending}
                        onClick={() => peerM.mutate({ id: sw.id, accept: true })}
                        className="btn-primary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs bg-emerald-600 hover:bg-emerald-700 text-white"
                      >
                        <CheckCircle className="w-3.5 h-3.5" aria-hidden="true" />
                        {t('portal.myAttendance.swaps.accept')}
                      </button>
                    </>
                  )}
                  {isRequester && (sw.status === 'pending_peer' || sw.status === 'pending_manager') && (
                    <button
                      type="button"
                      disabled={cancelM.isPending}
                      onClick={() => cancelM.mutate(sw.id)}
                      className="btn-secondary min-h-11 sm:min-h-8 sm:!py-1 sm:!px-2.5 sm:!text-xs"
                    >
                      {t('common.cancel')}
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
