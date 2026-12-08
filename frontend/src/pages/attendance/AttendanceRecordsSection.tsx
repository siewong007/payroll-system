import type { Dispatch, SetStateAction } from 'react';
import { useTranslation } from 'react-i18next';
import { MapPin, AlertCircle, Calendar, LogIn, LogOut, MoreVertical, ChevronLeft, ChevronRight, Pencil, AlertTriangle, Timer, WifiOff, Camera, ShieldAlert, Smartphone } from 'lucide-react';
import { type AttendanceRecordWithEmployee } from '@/api/attendance';
import { zonedDateKey } from '@/lib/attendance';
import { EmptyState } from '@/components/ui/EmptyState';
import { Skeleton } from '@/components/ui/Skeleton';
import { RecordCard } from './AttendanceRecordModals';
import {
  METHOD_CONFIG,
  STATUS_COLORS,
  attMethodLabel,
  attStatusLabel,
  formatDate,
  formatTime,
} from './attendanceHelpers';

export function AttendanceRecordsSection({
  isLoading,
  isFetching,
  isError,
  forbidden,
  canView,
  canEdit,
  records,
  filters,
  hasFilters,
  timeZone,
  refetch,
  clearFilters,
  page,
  perPage,
  total,
  totalPages,
  onPageChange,
  onEditRecord,
  onPhotoRecord,
}: {
  isLoading: boolean;
  isFetching: boolean;
  isError: boolean;
  forbidden: boolean;
  canView: boolean;
  canEdit: boolean;
  records: AttendanceRecordWithEmployee[];
  filters: {
    open_only: boolean;
    outside_geofence_only: boolean;
    offsite_network_only: boolean;
    has_photo?: boolean;
  };
  hasFilters: boolean;
  timeZone: string;
  refetch: () => void;
  clearFilters: () => void;
  page: number;
  perPage: number;
  total: number;
  totalPages: number;
  onPageChange: Dispatch<SetStateAction<number>>;
  onEditRecord: (r: AttendanceRecordWithEmployee) => void;
  onPhotoRecord: (r: AttendanceRecordWithEmployee) => void;
}) {
  const { t } = useTranslation();
  return (
    <>
            {/* Table */}
            {isLoading ? (
              <div
                role="status"
                aria-busy="true"
                aria-label={t('common.loading')}
                className="p-4 sm:p-5 space-y-3"
              >
                {[0, 1, 2, 3].map((i) => (
                  <Skeleton key={i} className="h-14 w-full rounded-xl" />
                ))}
              </div>
            ) : isError || !canView ? (
              <EmptyState
                icon={AlertCircle}
                title={forbidden ? t('attendance.page.forbidden') : t('attendance.page.loadFailed')}
                action={
                  !forbidden ? (
                    <button type="button" onClick={() => refetch()} className="btn-primary">
                      {t('common.retry')}
                    </button>
                  ) : undefined
                }
              />
            ) : records.length === 0 ? (
              <EmptyState
                icon={Calendar}
                title={
                  filters.open_only
                    ? t('attendance.page.emptyOpen')
                    : filters.outside_geofence_only
                      ? t('attendance.page.emptyOffsite')
                      : filters.offsite_network_only
                        ? t('attendance.page.emptyOffnetwork')
                        : filters.has_photo
                          ? t('attendance.page.emptyWithPhotos')
                          : t('attendance.page.empty')
                }
                action={
                  hasFilters ? (
                    <button type="button" onClick={clearFilters} className="btn-secondary">
                      {t('ux.table.clearFilters')}
                    </button>
                  ) : undefined
                }
              />
            ) : (
              <div className={isFetching && !isLoading ? 'opacity-75 transition-opacity' : undefined}>
                <div className="divide-y divide-[var(--border)] lg:hidden">
                  {records.map(r => (
                    <RecordCard
                      key={r.id}
                      record={r}
                      canEdit={canEdit}
                      timeZone={timeZone}
                      onEdit={() => onEditRecord(r)}
                      onViewPhotos={() => onPhotoRecord(r)}
                    />
                  ))}
                </div>

                <div className="hidden lg:block overflow-x-auto">
                  <table className="data-table">
                    <thead>
                      <tr>
                        {[
                          t('common.date'),
                          t('common.employee'),
                          t('attendance.records.checkIn'),
                          t('attendance.records.checkOut'),
                          t('attendance.summary.hours'),
                          t('attendance.records.method'),
                          t('common.status'),
                          t('attendance.records.location'),
                          ...(canEdit ? [''] : []),
                        ].map((h, idx) => (
                          <th key={`${h}-${idx}`}>
                            {h}
                          </th>
                        ))}
                      </tr>
                    </thead>
                    <tbody>
                      {records.map(r => {
                        const statusCfg = STATUS_COLORS[r.status as keyof typeof STATUS_COLORS];
                        const methodCfg = METHOD_CONFIG[r.method as keyof typeof METHOD_CONFIG];
                        const MethodIcon = methodCfg?.icon ?? MoreVertical;
                        const isAbsentPlaceholder = r.status === 'absent';
                        const overnightOut =
                          !isAbsentPlaceholder &&
                          Boolean(r.check_out_at) &&
                          zonedDateKey(r.check_out_at as string, timeZone) > zonedDateKey(r.check_in_at, timeZone);

                        return (
                          <tr key={r.id}>
                            <td className="whitespace-nowrap text-[var(--muted-foreground)] tabular-nums">
                              {formatDate(r.check_in_at, timeZone)}
                            </td>
                            <td>
                              <div className="font-medium text-[var(--foreground)]">{r.full_name}</div>
                              <div className="text-xs text-[var(--muted-foreground)]">{r.employee_number}</div>
                              {r.check_in_device_label && (
                                <div className="mt-0.5 inline-flex items-center gap-1 text-[11px] text-[var(--muted-foreground)]">
                                  <Smartphone className="w-3 h-3 shrink-0" aria-hidden="true" />
                                  <span>{r.check_in_device_label}</span>
                                </div>
                              )}
                              {r.notes && (
                                <div className="text-xs text-[var(--muted-foreground)] truncate max-w-[220px]" title={r.notes}>
                                  {r.notes}
                                </div>
                              )}
                            </td>
                            <td className="tabular-nums text-[var(--foreground)]/90 whitespace-nowrap">
                              <div className="flex items-center gap-1.5">
                                <LogIn className="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                                {isAbsentPlaceholder ? '—' : formatTime(r.check_in_at, timeZone)}
                              </div>
                            </td>
                            <td className="tabular-nums text-[var(--foreground)]/90 whitespace-nowrap">
                              <div className="flex items-center gap-1.5">
                                <LogOut className="w-3.5 h-3.5 text-[var(--muted-foreground)]" aria-hidden="true" />
                                {isAbsentPlaceholder ? '—' : formatTime(r.check_out_at, timeZone)}
                                {overnightOut && (
                                  <span className="badge badge-neutral !rounded !px-1 !py-px !text-[10px]">
                                    {t('attendance.records.nextDay')}
                                  </span>
                                )}
                              </div>
                            </td>
                            <td className="tabular-nums text-[var(--foreground)]/90 whitespace-nowrap">
                              {r.hours_worked != null ? (
                                <div className="text-xs">
                                  <span>{t('attendance.hoursShort', { value: Number(r.hours_worked).toFixed(1) })}</span>
                                  {r.overtime_hours != null && Number(r.overtime_hours) > 0 && (
                                    <span className="ml-1 text-amber-600 dark:text-amber-400 font-medium">
                                      <Timer className="w-3 h-3 inline" aria-hidden="true" /> {t('attendance.hoursOtShort', { value: Number(r.overtime_hours).toFixed(1) })}
                                    </span>
                                  )}
                                </div>
                              ) : (
                                <span className="text-[var(--subtle-foreground)] text-xs">—</span>
                              )}
                            </td>
                            <td className="whitespace-nowrap">
                              <div className={`flex items-center gap-1.5 ${methodCfg?.color ?? 'text-[var(--muted-foreground)]'}`}>
                                <MethodIcon className="w-3.5 h-3.5" aria-hidden="true" />
                                <span className="text-xs font-medium">{methodCfg ? attMethodLabel(r.method) : r.method}</span>
                              </div>
                            </td>
                            <td className="whitespace-nowrap">
                              <div className="flex flex-wrap items-center gap-1.5">
                                {statusCfg && (
                                  <span className={`px-2.5 py-0.5 rounded-full text-xs font-medium ${statusCfg}`}>
                                    {attStatusLabel(r.status)}
                                  </span>
                                )}
                                {r.early_leave_minutes != null && r.early_leave_minutes > 0 && (
                                  <span className="px-2.5 py-0.5 rounded-full text-xs font-medium bg-orange-50 text-orange-700 dark:bg-orange-500/15 dark:text-orange-300">
                                    {t('attendance.records.earlyLeave', { minutes: r.early_leave_minutes })}
                                  </span>
                                )}
                                {r.is_outside_geofence && (
                                  <span title={t('attendance.records.outsideGeofence')} className="text-amber-500 dark:text-amber-400">
                                    <AlertTriangle className="w-3.5 h-3.5" aria-label={t('attendance.records.outsideGeofence')} />
                                  </span>
                                )}
                                {r.is_offsite_network && (
                                  <span title={t('attendance.records.offsiteNetwork')} className="text-amber-600 dark:text-amber-400">
                                    <WifiOff className="w-3.5 h-3.5" aria-label={t('attendance.records.offsiteNetwork')} />
                                  </span>
                                )}
                                {r.anomaly_flags?.map((flag) => (
                                  <span
                                    key={flag}
                                    title={t(`attendance.anomalies.flags.${flag}`, { defaultValue: flag })}
                                    className="badge badge-danger !text-[11px]"
                                  >
                                    <ShieldAlert className="w-3 h-3" aria-hidden="true" />
                                    <span>{t(`attendance.anomalies.flags.${flag}`, { defaultValue: flag })}</span>
                                  </span>
                                ))}
                                {(r.check_in_photo_url || r.check_out_photo_url || r.check_in_photo_purged_at || r.check_out_photo_purged_at) && (
                                  <button
                                    type="button"
                                    onClick={() => onPhotoRecord(r)}
                                    title={t('attendance.photo.viewPhotos')}
                                    aria-label={`${t('attendance.photo.viewPhotos')} \u2014 ${r.full_name}`}
                                    className="inline-flex items-center gap-1 rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent-1)] hover:opacity-85 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                                  >
                                    <Camera className="w-3 h-3" aria-hidden="true" />
                                  </button>
                                )}
                              </div>
                            </td>
                            <td className="whitespace-nowrap">
                              {(r.latitude && r.longitude) || (r.checkout_latitude && r.checkout_longitude) ? (
                                <div className="flex flex-col gap-1 text-xs">
                                  {r.latitude && r.longitude && (
                                    <a
                                      href={`https://maps.google.com/?q=${r.latitude},${r.longitude}`}
                                      target="_blank"
                                      rel="noopener noreferrer"
                                      className="flex items-center gap-1 text-sky-600 dark:text-sky-400 hover:text-sky-700 dark:hover:text-sky-300 hover:underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                                    >
                                      <MapPin className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                                      {t('attendance.records.checkInLocation')}
                                    </a>
                                  )}
                                  {r.checkout_latitude && r.checkout_longitude && (
                                    <a
                                      href={`https://maps.google.com/?q=${r.checkout_latitude},${r.checkout_longitude}`}
                                      target="_blank"
                                      rel="noopener noreferrer"
                                      className="flex items-center gap-1 text-[var(--accent-1)] hover:underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                                    >
                                      <MapPin className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                                      {t('attendance.records.checkOutLocation')}
                                    </a>
                                  )}
                                </div>
                              ) : (
                                <span className="text-[var(--subtle-foreground)] text-xs">—</span>
                              )}
                            </td>
                            {canEdit && (
                              <td className="text-right">
                                <button
                                  type="button"
                                  onClick={() => onEditRecord(r)}
                                  className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 inline-flex items-center justify-center rounded-lg text-[var(--muted-foreground)] hover:text-[var(--foreground)] hover:bg-[var(--surface-subtle)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                                  title={t('attendance.records.editRecord')}
                                  aria-label={`${t('attendance.records.editRecord')} \u2014 ${r.full_name}`}
                                >
                                  <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                                </button>
                              </td>
                            )}
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
                {/* Pagination */}
                {totalPages > 1 && (
                  <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3 px-4 sm:px-5 py-3 border-t border-[var(--border)]">
                    <p className="text-xs text-[var(--muted-foreground)] tabular-nums">
                      {t('common.showing', { from: (page - 1) * perPage + 1, to: Math.min(page * perPage, total), total })}
                    </p>
                    <div className="flex sm:hidden items-center justify-between gap-2">
                      <button
                        type="button"
                        onClick={() => onPageChange(p => Math.max(1, p - 1))}
                        disabled={page <= 1}
                        aria-label={t('common.previousPage')}
                        className="btn-secondary disabled:opacity-40"
                      >
                        <ChevronLeft className="w-4 h-4" aria-hidden="true" />
                        {t('common.previousPage')}
                      </button>
                      <span className="text-xs font-medium text-[var(--muted-foreground)] tabular-nums">
                        {page} / {totalPages}
                      </span>
                      <button
                        type="button"
                        onClick={() => onPageChange(p => Math.min(totalPages, p + 1))}
                        disabled={page >= totalPages}
                        aria-label={t('common.nextPage')}
                        className="btn-secondary disabled:opacity-40"
                      >
                        {t('common.nextPage')}
                        <ChevronRight className="w-4 h-4" aria-hidden="true" />
                      </button>
                    </div>
                    <div className="hidden sm:flex items-center justify-center gap-1">
                      <button
                        type="button"
                        onClick={() => onPageChange(p => Math.max(1, p - 1))}
                        disabled={page <= 1}
                        aria-label={t('common.previousPage')}
                        className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-lg text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] disabled:opacity-30 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                      >
                        <ChevronLeft className="w-4 h-4" aria-hidden="true" />
                      </button>
                      {Array.from({ length: Math.min(totalPages, 5) }, (_, i) => {
                        let p: number;
                        if (totalPages <= 5) p = i + 1;
                        else if (page <= 3) p = i + 1;
                        else if (page >= totalPages - 2) p = totalPages - 4 + i;
                        else p = page - 2 + i;
                        return (
                          <button
                            key={p}
                            type="button"
                            onClick={() => onPageChange(p)}
                            aria-current={p === page ? 'page' : undefined}
                            className={`min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 rounded-lg text-xs font-medium tabular-nums transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                              p === page
                                ? 'bg-[var(--accent-1)] text-[var(--accent-fg)]'
                                : 'hover:bg-[var(--surface-subtle)] text-[var(--muted-foreground)] hover:text-[var(--foreground)]'
                            }`}
                          >
                            {p}
                          </button>
                        );
                      })}
                      <button
                        type="button"
                        onClick={() => onPageChange(p => Math.min(totalPages, p + 1))}
                        disabled={page >= totalPages}
                        aria-label={t('common.nextPage')}
                        className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9 flex items-center justify-center rounded-lg text-[var(--muted-foreground)] hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)] disabled:opacity-30 disabled:cursor-not-allowed focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                      >
                        <ChevronRight className="w-4 h-4" aria-hidden="true" />
                      </button>
                    </div>
                  </div>
                )}
              </div>
            )}
    </>
  );
}
