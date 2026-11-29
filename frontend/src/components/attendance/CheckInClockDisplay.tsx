import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Fingerprint, QrCode } from 'lucide-react';
import { type AttendanceMethodResponse, type AttendanceRecord } from '@/api/attendance';
import { formatDuration, formatScheduleTime, formatZonedClock, formatZonedDateLine, formatZonedDateTime, formatZonedTime, isPriorLocalDay, parseScheduleTime, shiftStanding, zonedParts, type TodayState } from '@/lib/attendance';

/** Isolated 1-second clock/elapsed ticker so CheckInCard buttons & scanner sheet stay calm. */
export function CheckInClockDisplay({
  state,
  record,
  tz,
  method,
}: {
  state: TodayState;
  record: AttendanceRecord | null;
  tz: string;
  method: AttendanceMethodResponse | undefined;
}) {
  const { t } = useTranslation();
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(id);
  }, []);

  const dateLine = formatZonedDateLine(now, tz);
  const clock = formatZonedClock(now, tz);
  const { hour, minute } = zonedParts(now, tz);
  const standing = shiftStanding(
    hour * 60 + minute,
    parseScheduleTime(method?.shift_start_time),
    method?.grace_minutes ?? 0,
  );
  const startLabel = formatScheduleTime(method?.shift_start_time);

  const elapsed =
    record?.check_in_at && state === 'checked-in'
      ? formatDuration(now.getTime() - new Date(record.check_in_at).getTime())
      : null;
  const overnight = record?.check_in_at && state === 'checked-in'
    ? isPriorLocalDay(record.check_in_at, tz, now)
    : false;

  const methodLabel =
    method?.method === 'face_id'
      ? t('attendance.checkin.faceId')
      : method?.method === 'qr_and_face_id'
        ? t('attendance.checkin.qrAndFaceId')
        : t('attendance.checkin.qrCode');
  const MethodIcon = method?.method === 'face_id' ? Fingerprint : QrCode;

  return (
    <>
      {/* Date + method */}
      <div className="flex items-start justify-between gap-3">
        <p className="text-sm text-white/75">{dateLine}</p>
        {method && (
          <span className="inline-flex items-center gap-1.5 rounded-full bg-white/10 px-2.5 py-1 text-[11px] font-medium text-white/85 shrink-0">
            <MethodIcon className="w-3 h-3" /> {methodLabel}
          </span>
        )}
      </div>

      {/* Clock / elapsed */}
      <div className="mt-3">
        {state === 'checked-in' && elapsed ? (
          <>
            <p className="text-4xl sm:text-5xl font-bold tabular-nums leading-none">{elapsed}</p>
            <p className="text-sm text-white/75 mt-2">
              {overnight
                ? t('attendance.checkin.onTheClockSinceDate', {
                    dateTime: formatZonedDateTime(record?.check_in_at, tz),
                  })
                : t('attendance.checkin.onTheClockSince', {
                    time: formatZonedTime(record?.check_in_at, tz),
                  })}
              {record?.status === 'late' && (
                <span className="text-amber-300"> · {t('attendance.checkin.markedLate')}</span>
              )}
            </p>
          </>
        ) : (
          <>
            <p
              className="text-4xl sm:text-5xl font-bold tabular-nums leading-none"
              aria-label={t('attendance.checkin.currentTime', { time: clock })}
            >
              {clock}
            </p>
            <p className="text-sm text-white/75 mt-2">
              {state === 'checked-out' ? (
                <>
                  {formatZonedTime(record?.check_in_at, tz)} –{' '}
                  {formatZonedTime(record?.check_out_at, tz)}
                  {record?.hours_worked != null && Number.isFinite(Number(record.hours_worked)) && (
                    <> · {t('attendance.checkin.hoursShort', { count: Number(record.hours_worked) })}</>
                  )}
                </>
              ) : startLabel && standing.kind !== 'unknown' ? (
                <>
                  {t('attendance.checkin.shiftStarts', { time: startLabel })}
                  {standing.kind === 'late' ? (
                    <span className="text-amber-300">
                      {' '}
                      ·{' '}
                      {t('attendance.checkin.pastGrace', {
                        duration: formatDuration(standing.minutes * 60_000),
                      })}
                    </span>
                  ) : (
                    <span className="text-emerald-300"> · {t('attendance.checkin.onTime')}</span>
                  )}
                </>
              ) : (
                t('attendance.checkin.ready')
              )}
            </p>
          </>
        )}
      </div>
    </>
  );
}

/** Brand navy card shell so white ink maintains crisp contrast without decorative gradients. */
export function Shell({ children }: { children: React.ReactNode }) {
  return (
    <section className="rounded-xl border border-white/10 bg-[#1B2E4B] dark:bg-[#141417] text-white p-5 sm:p-6">
      {children}
    </section>
  );
}

export function Spinner({ dark }: { dark?: boolean }) {
  return (
    <span
      aria-hidden
      className={`inline-block h-4 w-4 animate-spin rounded-full border-2 border-transparent ${
        dark ? 'border-t-[#1B2E4B] border-r-[#1B2E4B]/40' : 'border-t-white border-r-white/40'
      }`}
    />
  );
}
