import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Fingerprint, QrCode } from 'lucide-react';
import { type AttendanceMethodResponse, type AttendanceRecord } from '@/api/attendance';
import { formatDuration, formatZonedClock, formatZonedDateLine, formatZonedDateTime, formatZonedTime, isPriorLocalDay, type TodayState } from '@/lib/attendance';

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
        <p className="text-sm text-white/75 min-w-0">{dateLine}</p>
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
        ) : state === 'checked-out' ? (
          <>
            <p className="text-4xl sm:text-5xl font-bold tabular-nums leading-none">
              {record?.hours_worked != null && Number.isFinite(Number(record.hours_worked))
                ? t('attendance.checkin.hoursShort', { count: Number(record.hours_worked) })
                : formatZonedTime(record?.check_out_at, tz)}
            </p>
            <p className="text-sm text-white/75 mt-2">
              {formatZonedTime(record?.check_in_at, tz)} – {formatZonedTime(record?.check_out_at, tz)}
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
              {t('attendance.checkin.ready')}
            </p>
          </>
        )}
      </div>
    </>
  );
}

/** Hero card shell so white ink maintains crisp contrast across all seasonal and dark themes. */
export function Shell({ children }: { children: React.ReactNode }) {
  return (
    <section className="festive-hero rounded-xl border border-white/10 bg-[var(--hero-surface)] text-white p-4 sm:p-6">
      {children}
    </section>
  );
}

export function Spinner({ dark }: { dark?: boolean }) {
  return (
    <span
      aria-hidden
      className={`inline-block h-4 w-4 animate-spin rounded-full border-2 border-transparent ${
        dark ? 'border-t-[var(--hero-cta-fg)] border-r-[var(--hero-cta-fg)]/40' : 'border-t-white border-r-white/40'
      }`}
    />
  );
}
