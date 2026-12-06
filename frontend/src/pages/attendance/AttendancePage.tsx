import { type KeyboardEvent, lazy, Suspense, useEffect, useId, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useToast } from '@/lib/toast';
import { useConfirm } from '@/lib/confirm';
import { useQuery, useMutation, useQueryClient, keepPreviousData } from '@tanstack/react-query';
import { CalendarClock, ChevronDown, Clock, Filter, Loader2, Plus, AlertCircle, Download, ListChecks, Settings, Link2, ShieldAlert } from 'lucide-react';
import { getAttendanceMethod, getAttendanceRecords, downloadAttendanceCsv, runAbsentMarking, setCompanyAttendanceMethod, type AttendanceRecordWithEmployee } from '@/api/attendance';
import { useMediaQuery } from '@/hooks/useMediaQuery';
import { usePermissions } from '@/hooks/usePermissions';
import { getErrorMessage } from '@/lib/utils';
import { EmployeePicker } from '@/components/employees/EmployeePicker';
import { HelpArticleLink } from '@/pages/help/HelpArticleLink';
import { PageHeader } from '@/components/ui/PageHeader';
import { StatsBar, SummaryTab } from './AttendanceSummaryTab';
import { AttendancePhotoModal, EditAttendanceModal, ManualEntryModal } from './AttendanceRecordModals';
import { AttendanceRecordsSection } from './AttendanceRecordsSection';

const WorkScheduleCard = lazy(() =>
  import('@/components/attendance/WorkScheduleCard').then((m) => ({ default: m.WorkScheduleCard }))
);
const WorkingDaysEditor = lazy(() =>
  import('@/components/calendar/WorkingDaysEditor').then((m) => ({ default: m.WorkingDaysEditor }))
);
const ShiftsTab = lazy(() =>
  import('@/components/attendance/ShiftsTab').then((m) => ({ default: m.ShiftsTab }))
);
const GeofenceCard = lazy(() =>
  import('@/components/attendance/GeofenceCard').then((m) => ({ default: m.GeofenceCard }))
);
const NetworkCard = lazy(() =>
  import('@/components/attendance/NetworkCard').then((m) => ({ default: m.NetworkCard }))
);
const AttendanceSecurityCard = lazy(() =>
  import('@/components/attendance/AttendanceSecurityCard').then((m) => ({ default: m.AttendanceSecurityCard }))
);
const AttendanceAnomaliesTab = lazy(() =>
  import('@/components/attendance/AttendanceAnomaliesTab').then((m) => ({ default: m.AttendanceAnomaliesTab }))
);
const KioskCredentialsModal = lazy(() =>
  import('./KioskCredentialsModal').then((m) => ({ default: m.KioskCredentialsModal }))
);
import { attMethodLabel, attStatusLabel, todayInZone } from './attendanceHelpers';
const QrPanel = lazy(() => import('./QrPanel').then((m) => ({ default: m.QrPanel })));

// ─── Main Page ────────────────────────────────────────────────────────────────

/** Empty filter set. Named so "clear" and the triage shortcuts can't drift from
 *  the initial state as filters are added. */

type AttendanceTab = 'records' | 'summary' | 'anomalies' | 'shifts' | 'settings';

const NO_FILTERS = {
  date_from: '', date_to: '', status: '', method: '', employee_id: '',
  open_only: false, outside_geofence_only: false, offsite_network_only: false, flagged_only: false, has_photo: false,
};

export function AttendancePage() {
  const { t } = useTranslation();
  const toast = useToast();
  const confirmDialog = useConfirm();
  const [searchParams, setSearchParams] = useSearchParams();
  const { can } = usePermissions();
  const queryClient = useQueryClient();

  const urlStatus = searchParams.get('status') ?? '';
  const urlOpenOnly = searchParams.get('open_only') === '1';
  const urlOutsideGeofence = searchParams.get('outside_geofence') === '1';
  const urlOffsiteNetwork = searchParams.get('offsite_network') === '1';
  const urlFlagged = searchParams.get('flagged') === '1';
  const urlHasPhoto = searchParams.get('has_photo') === '1';
  const urlTab = searchParams.get('tab');

  const canView = can('view_attendance');
  const canEdit = can('manage_attendance');
  const canGenerateQr = can('generate_attendance_qr');
  const canManageKiosks = can('manage_kiosks');
  const canManageSchedule = can('manage_work_schedules');
  const canManageCalendar = can('manage_calendar');
  const canManageGeofence = can('manage_geofence');
  const canManageNetworks = can('manage_attendance_networks');
  const canConfigure = canManageSchedule || canManageCalendar || canManageGeofence || canManageNetworks || canEdit;

  const initialTab: AttendanceTab =
    urlTab === 'settings' && canConfigure
      ? 'settings'
      : urlTab === 'shifts' && canManageSchedule
        ? 'shifts'
      : urlTab === 'anomalies' && canView
        ? 'anomalies'
        : urlTab === 'summary'
          ? 'summary'
          : 'records';

  const [tab, setTab] = useState<AttendanceTab>(initialTab);
  const [filterOverrides, setFilterOverrides] = useState<typeof NO_FILTERS | null>(null);
  const [page, setPage] = useState(1);
  const tabsIdPrefix = useId();
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const filters = useMemo<typeof NO_FILTERS>(
    () =>
      filterOverrides ?? {
        ...NO_FILTERS,
        status: urlStatus,
        open_only: urlOpenOnly,
        outside_geofence_only: urlOutsideGeofence,
        offsite_network_only: urlOffsiteNetwork,
        flagged_only: urlFlagged,
        has_photo: urlHasPhoto,
      },
    [filterOverrides, urlStatus, urlOpenOnly, urlOutsideGeofence, urlOffsiteNetwork, urlFlagged, urlHasPhoto],
  );

  const [showManual, setShowManual] = useState(false);
  const [showHeaderKiosks, setShowHeaderKiosks] = useState(false);
  const [editRecord, setEditRecord] = useState<AttendanceRecordWithEmployee | null>(null);
  const [photoRecord, setPhotoRecord] = useState<AttendanceRecordWithEmployee | null>(null);
  const [exporting, setExporting] = useState(false);
  const [pageError, setPageError] = useState('');
  const [backfillDate, setBackfillDate] = useState('');
  const [filtersExpanded, setFiltersExpanded] = useState(false);
  const isDesktop = useMediaQuery('(min-width: 768px)', true);
  const perPage = 50;

  const { data: method } = useQuery({
    queryKey: ['attendance-method'],
    queryFn: getAttendanceMethod,
    enabled: canView || canConfigure || canManageKiosks || canGenerateQr,
  });

  const timeZone = method?.timezone || 'Asia/Kuala_Lumpur';
  const today = todayInZone(timeZone);

  const canSwitchMethod =
    Boolean(method?.allow_company_override) && can('set_company_attendance_method');

  const { data: result, isLoading, isFetching, isError, error, refetch } = useQuery({
    queryKey: ['attendance-records', filters, page],
    queryFn: () => getAttendanceRecords({
      date_from:   filters.date_from   || undefined,
      date_to:     filters.date_to     || undefined,
      status:      filters.status      || undefined,
      method:      filters.method      || undefined,
      employee_id: filters.employee_id || undefined,
      open_only:   filters.open_only   || undefined,
      outside_geofence_only: filters.outside_geofence_only || undefined,
      offsite_network_only: filters.offsite_network_only || undefined,
      flagged_only: filters.flagged_only || undefined,
      has_photo: filters.has_photo || undefined,
      page,
      per_page:  perPage,
    }),
    enabled: canView,
    placeholderData: keepPreviousData,
  });

  const records = result?.data ?? [];
  const totalPages = result?.total_pages ?? 1;
  const total = result?.total ?? 0;
  const forbidden = !canView || (error as { response?: { status?: number } } | null)?.response?.status === 403;

  const methodMut = useMutation({
    mutationFn: (m: string | null) => setCompanyAttendanceMethod(m),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['attendance-method'] });
      setPageError('');
    },
    onError: (e) => setPageError(getErrorMessage(e, t('attendance.page.methodFailed'))),
  });

  const backfillMut = useMutation({
    mutationFn: (date: string) => runAbsentMarking(date),
    onSuccess: (res) => {
      void queryClient.invalidateQueries({ queryKey: ['attendance-records'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-summary'] });
      setPageError('');
      setBackfillDate('');
      toast.success(t('attendance.page.backfillDone', { count: res.marked, date: res.date }));
    },
    onError: (e) => setPageError(getErrorMessage(e, t('attendance.page.backfillFailed'))),
  });

  // Reset to page 1 when filters change
  const updateFilter = (key: keyof typeof NO_FILTERS, value: string | boolean) => {
    setFilterOverrides((prev) => ({ ...(prev ?? filters), [key]: value }));
    setPage(1);
  };

  const clearFilters = () => {
    setFilterOverrides(NO_FILTERS);
    if (urlStatus || urlOpenOnly || urlOutsideGeofence || urlOffsiteNetwork || urlFlagged || urlHasPhoto) {
      const next = new URLSearchParams(searchParams);
      next.delete('status');
      next.delete('open_only');
      next.delete('outside_geofence');
      next.delete('offsite_network');
      next.delete('flagged');
      next.delete('has_photo');
      setSearchParams(next, { replace: true });
    }
    setPage(1);
  };

  const activeFilterCount = [
    filters.date_from,
    filters.date_to,
    filters.status,
    filters.method,
    filters.employee_id,
    filters.open_only,
    filters.outside_geofence_only,
    filters.offsite_network_only,
    filters.flagged_only,
    filters.has_photo,
  ].filter(Boolean).length;
  const hasFilters = activeFilterCount > 0;

  const showOpenSessions = () => {
    setTab('records');
    setFilterOverrides({ ...NO_FILTERS, open_only: true });
    setPage(1);
  };

  const handleBackfill = async () => {
    if (!backfillDate) return;
    const ok = await confirmDialog({
      description: t('attendance.page.backfillConfirm', { date: backfillDate }),
      confirmLabel: t('attendance.page.markAbsences'),
      variant: 'warning',
    });
    if (ok) {
      backfillMut.mutate(backfillDate);
    }
  };

  const tabItems = [
    ...(canView
      ? [
          { key: 'records' as const, label: t('attendance.page.tabs.records'), icon: Clock },
          { key: 'summary' as const, label: t('attendance.page.tabs.summary'), icon: ListChecks },
          { key: 'anomalies' as const, label: t('attendance.page.tabs.anomalies'), icon: ShieldAlert },
        ]
      : [{ key: 'records' as const, label: t('attendance.page.tabs.records'), icon: Clock }]),
    ...(canManageSchedule
      ? [{ key: 'shifts' as const, label: t('attendance.page.tabs.shifts'), icon: CalendarClock }]
      : []),
    ...(canConfigure
      ? [{ key: 'settings' as const, label: t('attendance.page.tabs.settings'), icon: Settings }]
      : []),
  ];

  const showQrPanel =
    (method?.method === 'qr_code' || method?.method === 'qr_and_face_id') &&
    (canGenerateQr || canManageKiosks);

  const handleTabKeyDown = (event: KeyboardEvent<HTMLButtonElement>, currentIndex: number) => {
    let targetIndex: number | null = null;
    if (event.key === 'ArrowRight') {
      targetIndex = (currentIndex + 1) % tabItems.length;
    } else if (event.key === 'ArrowLeft') {
      targetIndex = (currentIndex - 1 + tabItems.length) % tabItems.length;
    } else if (event.key === 'Home') {
      targetIndex = 0;
    } else if (event.key === 'End') {
      targetIndex = tabItems.length - 1;
    }
    if (targetIndex === null) return;
    event.preventDefault();
    const target = tabItems[targetIndex];
    if (!target) return;
    setTab(target.key);
    tabRefs.current[targetIndex]?.focus();
  };

  // On a phone the tab strip scrolls sideways; keep the open tab in view.
  const activeTabIndex = tabItems.findIndex((item) => item.key === tab);
  useEffect(() => {
    tabRefs.current[activeTabIndex]?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [activeTabIndex]);

  const activeTabId = `${tabsIdPrefix}-tab-${tab}`;
  const activePanelId = `${tabsIdPrefix}-panel-${tab}`;

  return (
    <div className="space-y-6">
      {/* Header */}
      <PageHeader
        className="mb-0"
        title={t('attendance.page.title')}
        actions={
          <div className="flex flex-wrap gap-2 shrink-0 w-full sm:w-auto">
            {canEdit && <HelpArticleLink slug="correct-attendance" compact />}
            {canManageKiosks && method?.method !== 'qr_code' && method?.method !== 'qr_and_face_id' && (
              <button
                type="button"
                onClick={() => setShowHeaderKiosks(true)}
                className="btn-secondary flex-1 sm:flex-none min-h-11 sm:min-h-10"
              >
                <Link2 className="w-4 h-4 shrink-0" aria-hidden="true" />
                {t('attendance.kioskModal.title')}
              </button>
            )}
            {canView && tab === 'records' && (
              <button
                type="button"
                onClick={async () => {
                  setExporting(true);
                  setPageError('');
                  try {
                    await downloadAttendanceCsv({
                      date_from:   filters.date_from   || undefined,
                      date_to:     filters.date_to     || undefined,
                      status:      filters.status      || undefined,
                      method:      filters.method      || undefined,
                      employee_id: filters.employee_id || undefined,
                      open_only:             filters.open_only || undefined,
                      outside_geofence_only: filters.outside_geofence_only || undefined,
                      offsite_network_only:  filters.offsite_network_only || undefined,
                      flagged_only:          filters.flagged_only || undefined,
                      has_photo:             filters.has_photo || undefined,
                    });
                  } catch (e) {
                    setPageError(getErrorMessage(e, t('attendance.page.exportFailed')));
                  } finally {
                    setExporting(false);
                  }
                }}
                disabled={exporting}
                className="btn-secondary flex-1 sm:flex-none min-h-11 sm:min-h-10"
              >
                {exporting ? (
                  <Loader2 className="w-4 h-4 shrink-0 animate-spin" aria-hidden="true" />
                ) : (
                  <Download className="w-4 h-4 shrink-0" aria-hidden="true" />
                )}
                {exporting ? t('common.exporting') : t('attendance.page.exportCsv')}
              </button>
            )}
            {canEdit && (
              <button
                type="button"
                onClick={() => setShowManual(true)}
                className="btn-primary flex-1 sm:flex-none min-h-11 sm:min-h-10"
              >
                <Plus className="w-4 h-4 shrink-0" aria-hidden="true" />
                {t('attendance.page.manualEntry')}
              </button>
            )}
          </div>
        }
      />

      {method && (
        <div className="-mt-3 text-sm text-gray-500 dark:text-slate-400 flex flex-wrap items-center gap-2">
          <span>{t('attendance.page.method')}</span>
          {canSwitchMethod ? (
            <select
              value={method.is_company_override ? method.method : ''}
              onChange={e => methodMut.mutate(e.target.value || null)}
              disabled={methodMut.isPending}
              aria-label={t('attendance.page.method')}
              className="form-input !w-auto min-h-11 sm:min-h-9 !py-1.5 !px-3 sm:text-sm font-medium disabled:opacity-50"
            >
              <option value="">
                {method.is_company_override
                  ? t('attendance.page.platformDefault')
                  : `${attMethodLabel(method.method)} (${t('attendance.page.methodDefault')})`}
              </option>
              <option value="qr_code">{attMethodLabel('qr_code')}</option>
              <option value="face_id">{attMethodLabel('face_id')}</option>
              <option value="qr_and_face_id">{attMethodLabel('qr_and_face_id')}</option>
            </select>
          ) : (
            <span className="font-medium text-gray-700 dark:text-slate-200">
              {attMethodLabel(method.method)}
            </span>
          )}
          {method.is_company_override && (
            <span className="text-xs bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-300 px-2 py-0.5 rounded-full font-medium">
              {t('attendance.page.companyOverride')}
            </span>
          )}
        </div>
      )}

      {pageError && (
        <div role="alert" className="px-4 py-3 rounded-xl bg-red-50 dark:bg-red-500/15 border border-red-200 dark:border-red-500/30 text-sm text-red-700 dark:text-red-300 flex items-center gap-2">
          <AlertCircle className="w-4 h-4 shrink-0" aria-hidden="true" />
          {pageError}
        </div>
      )}

      {canView && <StatsBar today={today} onShowOpen={showOpenSessions} />}

      {/* Tabs */}
      <div role="tablist" aria-label={t('attendance.page.title')} className="flex items-center gap-1 border-b border-gray-200 dark:border-slate-800 overflow-x-auto">
        {tabItems.map((item, idx) => {
          const selected = tab === item.key;
          return (
            <button
              key={item.key}
              ref={(el) => {
                tabRefs.current[idx] = el;
              }}
              id={`${tabsIdPrefix}-tab-${item.key}`}
              type="button"
              role="tab"
              aria-selected={selected}
              tabIndex={selected ? 0 : -1}
              aria-controls={selected ? activePanelId : undefined}
              onClick={() => setTab(item.key)}
              onKeyDown={(e) => handleTabKeyDown(e, idx)}
              className={`min-h-11 flex items-center gap-1.5 px-4 py-2.5 text-sm font-medium border-b-2 -mb-px transition-colors whitespace-nowrap shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                selected
                  ? 'border-[var(--accent-1)] text-gray-900 dark:text-slate-100'
                  : 'border-transparent text-gray-500 dark:text-slate-400 hover:text-gray-800 dark:hover:text-slate-200'
              }`}
            >
              <item.icon className="w-4 h-4" aria-hidden="true" />
              {item.label}
            </button>
          );
        })}
      </div>

      <div id={activePanelId} role="tabpanel" aria-labelledby={activeTabId}>
      {tab === 'shifts' && canManageSchedule ? (
        <Suspense fallback={null}>
          <ShiftsTab />
        </Suspense>
      ) : tab === 'settings' && canConfigure ? (
        <Suspense fallback={null}>
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
            {(canManageSchedule || canManageCalendar) && (
              <div className="space-y-6">
                {canManageSchedule && <WorkScheduleCard />}
                {canManageCalendar && <WorkingDaysEditor canManage={canManageCalendar} />}
              </div>
            )}
            {canManageGeofence && <GeofenceCard />}
            {(canEdit || canView) && <AttendanceSecurityCard canManage={canEdit} />}
            {canManageNetworks && (
              <div className="lg:col-span-2">
                <NetworkCard enabled={canManageNetworks} />
              </div>
            )}
          </div>
        </Suspense>
      ) : tab === 'anomalies' && canView ? (
        <Suspense fallback={null}>
          <AttendanceAnomaliesTab
            today={today}
            onViewFlaggedRecords={() => {
              setTab('records');
              setFilterOverrides({ ...NO_FILTERS, flagged_only: true });
              setPage(1);
            }}
            onViewPairRecords={(employeeId, dateFrom, dateTo) => {
              setTab('records');
              setFilterOverrides({
                ...NO_FILTERS,
                employee_id: employeeId,
                ...(dateFrom ? { date_from: dateFrom } : {}),
                ...(dateTo ? { date_to: dateTo } : {}),
              });
              setPage(1);
            }}
            onReviewDevices={() => {
              if (canConfigure) setTab('settings');
            }}
          />
        </Suspense>
      ) : tab === 'summary' && canView ? (
        <SummaryTab today={today} canExport={canView} canView={canView} />
      ) : (
      <div className={`grid grid-cols-1 gap-6 ${showQrPanel ? '2xl:grid-cols-[300px_minmax(0,1fr)]' : ''}`}>
        {/* QR Panel — only in QR mode */}
        {showQrPanel && (
          <Suspense fallback={null}>
            <div>
              <QrPanel canGenerate={canGenerateQr} canManageKiosks={canManageKiosks} />
            </div>
          </Suspense>
        )}

        {/* Records Table */}
        <div className="min-w-0">
          <div className="card !p-0 overflow-hidden">
            {/* Filters */}
            {!isDesktop && (
              <div className="p-3.5 space-y-3 border-b border-gray-100 dark:border-slate-800">
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    aria-expanded={filtersExpanded}
                    onClick={() => setFiltersExpanded((prev) => !prev)}
                    className="btn-secondary flex-1 justify-between min-h-11 px-3 text-sm"
                  >
                    <span className="inline-flex items-center gap-2">
                      <Filter className="w-4 h-4" aria-hidden="true" />
                      <span>{t('attendance.page.filters')}</span>
                      {activeFilterCount > 0 && (
                        <span className="inline-flex items-center justify-center min-w-5 h-5 px-1.5 rounded-full bg-[var(--accent-1)] text-[var(--accent-fg)] text-xs font-semibold tabular-nums">
                          {activeFilterCount}
                        </span>
                      )}
                    </span>
                    <ChevronDown
                      className={`w-4 h-4 transition-transform ${filtersExpanded ? 'rotate-180' : ''}`}
                      aria-hidden="true"
                    />
                  </button>
                  {hasFilters && (
                    <button
                      type="button"
                      onClick={clearFilters}
                      className="btn-secondary min-h-11 px-3 text-xs shrink-0"
                    >
                      {t('common.clear')}
                    </button>
                  )}
                </div>

                {/* Quick 1-tap triage toggles for phone admins */}
                <div className="flex gap-1.5 overflow-x-auto pb-0.5">
                  {(
                    [
                      ['open_only', 'attendance.page.openOnly'],
                      ['outside_geofence_only', 'attendance.page.offsiteOnly'],
                      ['offsite_network_only', 'attendance.page.offsiteNetworkOnly'],
                      ['flagged_only', 'attendance.page.flaggedOnly'],
                      ['has_photo', 'attendance.page.withPhotos'],
                    ] as const
                  ).map(([key, labelKey]) => {
                    const active = filters[key];
                    return (
                      <button
                        key={key}
                        type="button"
                        aria-pressed={active}
                        onClick={() => updateFilter(key, !active)}
                        className={`min-h-11 px-3 rounded-xl text-xs font-medium whitespace-nowrap shrink-0 border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                          active
                            ? 'bg-[var(--accent-1)] text-[var(--accent-fg)] border-transparent'
                            : 'bg-gray-50 dark:bg-slate-800/70 text-gray-700 dark:text-slate-200 border-gray-200 dark:border-slate-700'
                        }`}
                      >
                        {t(labelKey)}
                      </button>
                    );
                  })}
                </div>

                <EmployeePicker
                  value={filters.employee_id}
                  onChange={(id) => updateFilter('employee_id', id)}
                  placeholder={t('attendance.page.filterEmployee')}
                />

                {filtersExpanded && (
                  <div className="space-y-3 pt-2 border-t border-gray-100 dark:border-slate-800">
                    <div className="grid grid-cols-2 gap-2.5">
                      <label className="flex flex-col gap-1 min-w-0">
                        <span className="text-xs font-medium text-gray-500 dark:text-slate-400">{t('attendance.page.from')}</span>
                        <input
                          type="date"
                          value={filters.date_from}
                          max={filters.date_to || undefined}
                          onChange={e => updateFilter('date_from', e.target.value)}
                          aria-label={t('attendance.page.from')}
                          className="form-input w-full min-w-0 max-w-full min-h-11 !py-1.5"
                        />
                      </label>
                      <label className="flex flex-col gap-1 min-w-0">
                        <span className="text-xs font-medium text-gray-500 dark:text-slate-400">{t('attendance.page.to')}</span>
                        <input
                          type="date"
                          value={filters.date_to}
                          min={filters.date_from || undefined}
                          onChange={e => updateFilter('date_to', e.target.value)}
                          aria-label={t('attendance.page.to')}
                          className="form-input w-full min-w-0 max-w-full min-h-11 !py-1.5"
                        />
                      </label>
                    </div>
                    <div className="grid grid-cols-2 gap-2.5">
                      <select
                        value={filters.status}
                        onChange={e => updateFilter('status', e.target.value)}
                        aria-label={t('attendance.page.allStatus')}
                        className="form-input w-full min-w-0 min-h-11 !py-1.5"
                      >
                        <option value="">{t('attendance.page.allStatus')}</option>
                        <option value="present">{attStatusLabel('present')}</option>
                        <option value="late">{attStatusLabel('late')}</option>
                        <option value="absent">{attStatusLabel('absent')}</option>
                        <option value="half_day">{attStatusLabel('half_day')}</option>
                      </select>
                      <select
                        value={filters.method}
                        onChange={e => updateFilter('method', e.target.value)}
                        aria-label={t('attendance.page.allMethods')}
                        className="form-input w-full min-w-0 min-h-11 !py-1.5"
                      >
                        <option value="">{t('attendance.page.allMethods')}</option>
                        <option value="qr_code">{attMethodLabel('qr_code')}</option>
                        <option value="face_id">{attMethodLabel('face_id')}</option>
                        <option value="qr_and_face_id">{attMethodLabel('qr_and_face_id')}</option>
                        <option value="kiosk_photo">{attMethodLabel('kiosk_photo')}</option>
                        <option value="manual">{attMethodLabel('manual')}</option>
                      </select>
                    </div>
                  </div>
                )}
              </div>
            )}

            {isDesktop && (
              <div className="flex flex-wrap items-end gap-2.5 sm:gap-3 p-4 sm:p-5 border-b border-gray-100 dark:border-slate-800">
                <div className="flex w-full sm:w-auto items-center gap-2 self-center text-sm text-gray-600 dark:text-slate-300">
                  <Filter className="w-4 h-4" aria-hidden="true" /> {t('attendance.page.filters')}
                </div>
                <label className="flex flex-col gap-1 min-w-[8.5rem] flex-1 sm:flex-none">
                  <span className="text-xs font-medium text-gray-500 dark:text-slate-400">{t('attendance.page.from')}</span>
                  <input
                    type="date"
                    value={filters.date_from}
                    max={filters.date_to || undefined}
                    onChange={e => updateFilter('date_from', e.target.value)}
                    aria-label={t('attendance.page.from')}
                    className="form-input !w-full min-h-11 sm:min-h-9 !py-1.5 sm:text-xs"
                  />
                </label>
                <label className="flex flex-col gap-1 min-w-[8.5rem] flex-1 sm:flex-none">
                  <span className="text-xs font-medium text-gray-500 dark:text-slate-400">{t('attendance.page.to')}</span>
                  <input
                    type="date"
                    value={filters.date_to}
                    min={filters.date_from || undefined}
                    onChange={e => updateFilter('date_to', e.target.value)}
                    aria-label={t('attendance.page.to')}
                    className="form-input !w-full min-h-11 sm:min-h-9 !py-1.5 sm:text-xs"
                  />
                </label>
                <select
                  value={filters.status}
                  onChange={e => updateFilter('status', e.target.value)}
                  aria-label={t('attendance.page.allStatus')}
                  className="form-input !w-auto min-w-[8.5rem] min-h-11 sm:min-h-9 flex-1 sm:flex-none !py-1.5 sm:text-xs"
                >
                  <option value="">{t('attendance.page.allStatus')}</option>
                  <option value="present">{attStatusLabel('present')}</option>
                  <option value="late">{attStatusLabel('late')}</option>
                  <option value="absent">{attStatusLabel('absent')}</option>
                  <option value="half_day">{attStatusLabel('half_day')}</option>
                </select>
                <select
                  value={filters.method}
                  onChange={e => updateFilter('method', e.target.value)}
                  aria-label={t('attendance.page.allMethods')}
                  className="form-input !w-auto min-w-[8.5rem] min-h-11 sm:min-h-9 flex-1 sm:flex-none !py-1.5 sm:text-xs"
                >
                  <option value="">{t('attendance.page.allMethods')}</option>
                  <option value="qr_code">{attMethodLabel('qr_code')}</option>
                  <option value="face_id">{attMethodLabel('face_id')}</option>
                  <option value="qr_and_face_id">{attMethodLabel('qr_and_face_id')}</option>
                  <option value="kiosk_photo">{attMethodLabel('kiosk_photo')}</option>
                  <option value="manual">{attMethodLabel('manual')}</option>
                </select>
                <label className="min-h-11 sm:min-h-9 flex w-full sm:w-auto items-center gap-2 text-sm text-gray-600 dark:text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={filters.open_only}
                    onChange={e => updateFilter('open_only', e.target.checked)}
                    className="w-4 h-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('attendance.page.openOnly')}
                </label>
                <label className="min-h-11 sm:min-h-9 flex w-full sm:w-auto items-center gap-2 text-sm text-gray-600 dark:text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={filters.outside_geofence_only}
                    onChange={e => updateFilter('outside_geofence_only', e.target.checked)}
                    className="w-4 h-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('attendance.page.offsiteOnly')}
                </label>
                <label className="min-h-11 sm:min-h-9 flex w-full sm:w-auto items-center gap-2 text-sm text-gray-600 dark:text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={filters.offsite_network_only}
                    onChange={e => updateFilter('offsite_network_only', e.target.checked)}
                    className="w-4 h-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('attendance.page.offsiteNetworkOnly')}
                </label>
                <label className="min-h-11 sm:min-h-9 flex w-full sm:w-auto items-center gap-2 text-sm text-gray-600 dark:text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={filters.flagged_only}
                    onChange={e => updateFilter('flagged_only', e.target.checked)}
                    className="w-4 h-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('attendance.page.flaggedOnly')}
                </label>
                <label className="min-h-11 sm:min-h-9 flex w-full sm:w-auto items-center gap-2 text-sm text-gray-600 dark:text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={filters.has_photo}
                    onChange={e => updateFilter('has_photo', e.target.checked)}
                    className="w-4 h-4 rounded border-gray-300 dark:border-slate-600 accent-[var(--accent-1)]"
                  />
                  {t('attendance.page.withPhotos')}
                </label>
                {hasFilters && (
                  <button
                    type="button"
                    onClick={clearFilters}
                    className="min-h-11 sm:min-h-9 px-2 text-xs text-gray-500 dark:text-slate-400 hover:text-gray-900 dark:hover:text-slate-100 underline rounded focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
                  >
                    {t('common.clear')}
                  </button>
                )}
                <div className="w-full sm:w-72">
                  <EmployeePicker
                    value={filters.employee_id}
                    onChange={(id) => updateFilter('employee_id', id)}
                    placeholder={t('attendance.page.filterEmployee')}
                  />
                </div>
              </div>
            )}

            {/* Backfill */}
            {canEdit && (isDesktop || filtersExpanded) && (
              <div className="flex flex-col sm:flex-row sm:flex-wrap sm:items-center gap-2 px-4 sm:px-5 py-3 border-b border-gray-100 dark:border-slate-800 bg-gray-50/60 dark:bg-slate-950/40">
                <span className="text-xs text-gray-500 dark:text-slate-400">
                  {t('attendance.page.backfillHint')}
                </span>
                <div className="flex items-center gap-2">
                  <input
                    type="date"
                    value={backfillDate}
                    max={today}
                    onChange={e => setBackfillDate(e.target.value)}
                    aria-label={t('attendance.page.markAbsences')}
                    className="form-input flex-1 sm:flex-none sm:!w-auto min-w-0 max-w-full min-h-11 sm:min-h-9 !py-1.5 !px-2.5 sm:text-xs"
                  />
                  <button
                    type="button"
                    onClick={() => void handleBackfill()}
                    disabled={!backfillDate || backfillMut.isPending}
                    className="btn-secondary min-h-11 sm:min-h-9 !py-1.5 !px-3 sm:text-xs shrink-0"
                  >
                    {backfillMut.isPending && <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />}
                    {backfillMut.isPending ? t('common.running') : t('attendance.page.markAbsences')}
                  </button>
                </div>
                <span className="text-xs text-gray-500 dark:text-slate-400">
                  {t('attendance.page.backfillSafe')}
                </span>
              </div>
            )}

            <AttendanceRecordsSection
              isLoading={isLoading}
              isFetching={isFetching}
              isError={isError}
              forbidden={forbidden}
              canView={canView}
              canEdit={canEdit}
              records={records}
              filters={filters}
              hasFilters={hasFilters}
              timeZone={timeZone}
              refetch={() => void refetch()}
              clearFilters={clearFilters}
              page={page}
              perPage={perPage}
              total={total}
              totalPages={totalPages}
              onPageChange={setPage}
              onEditRecord={setEditRecord}
              onPhotoRecord={setPhotoRecord}
            />

          </div>
        </div>
      </div>
      )}
      </div>

      {showManual && <ManualEntryModal timeZone={timeZone} onClose={() => setShowManual(false)} />}
      {showHeaderKiosks && (
        <Suspense fallback={null}>
          <KioskCredentialsModal onClose={() => setShowHeaderKiosks(false)} />
        </Suspense>
      )}
      {editRecord && (
        <EditAttendanceModal
          record={editRecord}
          timeZone={timeZone}
          onClose={() => setEditRecord(null)}
        />
      )}
      {photoRecord && (
        <AttendancePhotoModal
          record={photoRecord}
          timeZone={timeZone}
          onClose={() => setPhotoRecord(null)}
        />
      )}
    </div>
  );
}
