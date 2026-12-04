import { useTranslation } from 'react-i18next';
import { CheckCircle2, Clock, Info, Loader2, MapPin, Navigation, QrCode, RefreshCw, ShieldAlert, Smartphone, WifiOff, XCircle } from 'lucide-react';
import { isDeviceKeySupported } from '@/lib/deviceKey';
import { formatTimeSeconds } from '@/lib/format';
import { translateServerMessage } from '@/lib/utils';
import type { State } from './attendanceScanUtils';

export function AttendanceScanStatusCard({
  state,
  error,
  record,
  userFullName,
  enrollingDevice,
  enrollPending = false,
  portalOnly,
  attendanceHref,
  fallbackHref,
  retry,
  onEnrollDevice,
  onNavigate,
}: {
  state: State;
  error: string;
  record: { check_in_at: string } | null;
  userFullName: string | undefined;
  enrollingDevice: boolean;
  enrollPending?: boolean;
  portalOnly: boolean;
  attendanceHref: string;
  fallbackHref: string;
  retry: () => void;
  onEnrollDevice: () => void;
  onNavigate: (to: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <>
          {/* Bound device not enrolled / pending / revoked */}
          {state === 'device-not-approved' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-amber-50 dark:bg-amber-500/15 border border-amber-200 dark:border-amber-500/30 rounded-xl flex items-center justify-center">
                  <ShieldAlert className="w-8 h-8 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">
                    {t('attendance.device.blockedTitle')}
                  </h1>
                  <p className="text-sm text-[var(--muted-foreground)] break-words">{translateServerMessage(error)}</p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                {!enrollPending && isDeviceKeySupported() && (
                  <button
                    type="button"
                    disabled={enrollingDevice}
                    onClick={() => void onEnrollDevice()}
                    className="btn-primary w-full min-h-11 justify-center rounded-lg"
                  >
                    <Smartphone className="w-4 h-4" aria-hidden="true" />
                    {enrollingDevice ? t('common.loading') : t('attendance.device.enrollButton')}
                  </button>
                )}
                <button
                  type="button"
                  onClick={retry}
                  className={enrollPending ? 'btn-primary w-full min-h-11 justify-center rounded-lg' : 'btn-secondary w-full min-h-11 justify-center rounded-lg'}
                >
                  <RefreshCw className="w-4 h-4" aria-hidden="true" /> {t('common.retry')}
                </button>
                <button
                  type="button"
                  onClick={() => onNavigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          {/* Locating */}
          {state === 'locating' && (
            <div role="status" className="flex flex-col items-center gap-4">
              <div className="w-16 h-16 bg-[var(--accent-soft)] rounded-xl flex items-center justify-center">
                <MapPin className="w-8 h-8 text-[var(--accent-1)] motion-safe:animate-pulse" aria-hidden="true" />
              </div>
              <div>
                <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.locating')}</h1>
                <p className="text-sm text-[var(--muted-foreground)]">{t('attendance.scan.locatingBody')}</p>
              </div>
            </div>
          )}

          {/* Checking in */}
          {state === 'checking-in' && (
            <div role="status" className="flex flex-col items-center gap-4">
              <div className="w-16 h-16 bg-[var(--accent-soft)] rounded-xl flex items-center justify-center">
                <Loader2 className="w-8 h-8 text-[var(--accent-1)] animate-spin" aria-hidden="true" />
              </div>
              <div>
                <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.checkingIn')}</h1>
                <p className="text-sm text-[var(--muted-foreground)]">{t('attendance.scan.checkingInBody')}</p>
              </div>
            </div>
          )}

          {/* Success */}
          {state === 'success' && (
            <>
              <div role="status" className="flex flex-col items-center gap-4 w-full">
                <div className="w-16 h-16 bg-emerald-50 dark:bg-emerald-500/15 border border-emerald-200 dark:border-emerald-500/30 rounded-xl flex items-center justify-center">
                  <CheckCircle2 className="w-8 h-8 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.checkedIn')}</h1>
                  {record && (
                    <div className="space-y-1">
                      <p className="text-2xl font-bold text-[var(--foreground)] tabular-nums">
                        {formatTimeSeconds(record.check_in_at)}
                      </p>
                      <p className="text-sm text-[var(--muted-foreground)]">
                        {t('attendance.scan.welcome', { name: userFullName })}
                      </p>
                    </div>
                  )}
                </div>
                <div className="w-full bg-emerald-50 dark:bg-emerald-500/15 border border-emerald-200 dark:border-emerald-500/30 rounded-lg p-3.5 text-emerald-700 dark:text-emerald-200 text-sm">
                  {t('attendance.scan.recorded')}
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate(attendanceHref)}
                className="btn-primary w-full min-h-11 justify-center rounded-lg"
              >
                {t('attendance.scan.viewMyAttendance')}
              </button>
            </>
          )}

          {/* Already checked in — not a failure: attendance is recorded. */}
          {state === 'already-checked-in' && (
            <>
              <div role="status" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-[var(--accent-soft)] rounded-xl flex items-center justify-center">
                  <Info className="w-8 h-8 text-[var(--accent-1)]" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.alreadyTitle')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)]">
                    {t('attendance.scan.alreadyBody')}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate(attendanceHref)}
                className="btn-primary w-full min-h-11 justify-center rounded-lg"
              >
                {t('attendance.scan.viewMyAttendance')}
              </button>
            </>
          )}

          {/* Location required — actionable, with a retry on the same token. */}
          {state === 'location-required' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-amber-50 dark:bg-amber-500/15 border border-amber-200 dark:border-amber-500/30 rounded-xl flex items-center justify-center">
                  <MapPin className="w-8 h-8 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.locationNeeded')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)] break-words">{translateServerMessage(error)}</p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                <button
                  type="button"
                  onClick={retry}
                  className="btn-primary w-full min-h-11 justify-center rounded-lg"
                >
                  <RefreshCw className="w-4 h-4" aria-hidden="true" /> {t('attendance.scan.enableLocationRetry')}
                </button>
                <button
                  type="button"
                  onClick={() => onNavigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          {/* Off-site geofence */}
          {state === 'outside-geofence' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-amber-50 dark:bg-amber-500/15 border border-amber-200 dark:border-amber-500/30 rounded-xl flex items-center justify-center">
                  <Navigation className="w-8 h-8 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.notAtLocation')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)] break-words">{translateServerMessage(error)}</p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                <button
                  type="button"
                  onClick={retry}
                  className="btn-primary w-full min-h-11 justify-center rounded-lg"
                >
                  <RefreshCw className="w-4 h-4" aria-hidden="true" /> {t('attendance.scan.movedRetry')}
                </button>
                <button
                  type="button"
                  onClick={() => onNavigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          {/* Off-network */}
          {state === 'offsite-network' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-amber-50 dark:bg-amber-500/15 border border-amber-200 dark:border-amber-500/30 rounded-xl flex items-center justify-center">
                  <WifiOff className="w-8 h-8 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.offsiteTitle')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)] break-words">
                    {t('attendance.checkin.offsiteSuffix', { message: translateServerMessage(error) })}
                  </p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                <button
                  type="button"
                  onClick={retry}
                  className="btn-primary w-full min-h-11 justify-center rounded-lg"
                >
                  <RefreshCw className="w-4 h-4" aria-hidden="true" /> {t('common.retry')}
                </button>
                <button
                  type="button"
                  onClick={() => onNavigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          {/* Expired or revoked token — open scanner to read a fresh kiosk code */}
          {state === 'expired-code' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-amber-50 dark:bg-amber-500/15 border border-amber-200 dark:border-amber-500/30 rounded-xl flex items-center justify-center">
                  <Clock className="w-8 h-8 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.expiredTitle')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)]">{translateServerMessage(error)}</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate(attendanceHref)}
                className="btn-primary w-full min-h-11 justify-center rounded-lg"
              >
                {t('attendance.scan.openScanner')}
              </button>
            </>
          )}

          {/* Unclosed previous session */}
          {state === 'stale-session' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-amber-50 dark:bg-amber-500/15 border border-amber-200 dark:border-amber-500/30 rounded-xl flex items-center justify-center">
                  <Clock className="w-8 h-8 text-amber-600 dark:text-amber-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.failedTitle')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)]">{translateServerMessage(error)}</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate(attendanceHref)}
                className="btn-primary w-full min-h-11 justify-center rounded-lg"
              >
                {t('attendance.scan.viewMyAttendance')}
              </button>
            </>
          )}

          {/* Account without employee profile */}
          {state === 'no-employee' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-red-50 dark:bg-red-500/15 border border-red-200 dark:border-red-500/30 rounded-xl flex items-center justify-center">
                  <XCircle className="w-8 h-8 text-red-600 dark:text-red-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.failedTitle')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)]">{error}</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate(fallbackHref)}
                className="btn-secondary w-full min-h-11 justify-center rounded-lg"
              >
                {portalOnly ? t('attendance.scan.goToPortal') : t('attendance.scan.backToHome')}
              </button>
            </>
          )}

          {/* Error */}
          {state === 'error' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-red-50 dark:bg-red-500/15 border border-red-200 dark:border-red-500/30 rounded-xl flex items-center justify-center">
                  <XCircle className="w-8 h-8 text-red-600 dark:text-red-400" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.failedTitle')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)] break-words">{translateServerMessage(error)}</p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                <button
                  type="button"
                  onClick={retry}
                  className="btn-primary w-full min-h-11 justify-center rounded-lg"
                >
                  <RefreshCw className="w-4 h-4" aria-hidden="true" /> {t('common.retry')}
                </button>
                <button
                  type="button"
                  onClick={() => onNavigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          {/* No token */}
          {state === 'no-token' && (
            <>
              <div role="alert" className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-[var(--surface-subtle)] border border-[var(--border)] rounded-xl flex items-center justify-center">
                  <QrCode className="w-8 h-8 text-[var(--muted-foreground)]" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('attendance.scan.invalidQr')}</h1>
                  <p className="text-sm text-[var(--muted-foreground)]">{t('attendance.scan.invalidQrBody')}</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate(fallbackHref)}
                className="btn-primary w-full min-h-11 justify-center rounded-lg"
              >
                {portalOnly ? t('attendance.scan.goToPortal') : t('attendance.scan.backToHome')}
              </button>
            </>
          )}
    </>
  );
}
