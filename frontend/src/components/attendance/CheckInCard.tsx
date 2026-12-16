import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Link, useLocation } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Camera, CheckCircle2, Fingerprint, LogIn, LogOut, MapPin, QrCode, RefreshCw, ScanLine, ShieldCheck, ShieldAlert, Smartphone, TriangleAlert, Wifi, X } from 'lucide-react';
import { beginFaceIdCheckIn, checkInFaceId, checkInQr, checkInQrFaceId, checkOut, claimQrToken, enrollAttendanceDevice, getAttendanceMethod, getMyAttendanceDevices, getMyTodayAttendance, issueDeviceChallenge, type AttendanceCheckOptions, type EmployeeAttendanceDevice } from '@/api/attendance';
import { getPasskeyCredential, type AuthenticationResponseJSON } from '@/lib/webauthn';
import { useAuth } from '@/context/AuthContext';
import { getErrorMessage } from '@/lib/utils';
import { buzz, classifyCheckInError, deriveTodayState, formatZonedTime, getGeolocationResult, type CheckInFailure, type GeolocationResult } from '@/lib/attendance';
import { detectDefaultDeviceLabel, deviceScopeKey, getEnrolledDeviceId, getOrCreateDeviceKey, isDeviceKeySupported, resolveRotation, enrollReplacementKey, setEnrolledDeviceId, signDeviceChallenge } from '@/lib/deviceKey';
import { QrScanSheet } from './QrScanSheet';
import { LivePhotoCaptureModal } from './LivePhotoCaptureModal';
import { PersonalKioskPassModal } from './PersonalKioskPassModal';
import { CheckInClockDisplay, Shell, Spinner } from './CheckInClockDisplay';
import { QrFaceIdStepModal } from './QrFaceIdStepModal';

const FALLBACK_TZ = 'Asia/Kuala_Lumpur';
const EMPTY_DEVICES: EmployeeAttendanceDevice[] = [];

type Feedback = { tone: 'success' | 'error' | 'info'; text: string; href?: string; hrefLabel?: string };
type PendingPhotoAction =
  | { kind: 'qr'; token: string }
  | { kind: 'face_id'; challengeId: string; credential: AuthenticationResponseJSON }
  | { kind: 'qr_face_id'; token: string; challengeId: string; credential: AuthenticationResponseJSON }
  | { kind: 'check_out'; expectedRecordId?: string };

/**
 * The employee's whole attendance interaction, in one tap.
 */
export function CheckInCard() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const location = useLocation();
  const queryClient = useQueryClient();

  const [scanning, setScanning] = useState(false);
  const [confirmingOut, setConfirmingOut] = useState(false);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [scanErrorText, setScanErrorText] = useState('');
  const [claiming, setClaiming] = useState(false);
  const [scanErrorKind, setScanErrorKind] = useState<CheckInFailure | null>(null);
  const [pendingQrToken, setPendingQrToken] = useState<string | null>(null);
  const [pendingPhoto, setPendingPhoto] = useState<PendingPhotoAction | null>(null);
  const [kioskPassOpen, setKioskPassOpen] = useState(false);
  const [localDeviceId, setLocalDeviceId] = useState<string | null>(null);

  const activeQrScanRef = useRef<symbol | null>(null);
  useEffect(() => () => { activeQrScanRef.current = null; }, []);

  const warmCoordsRef = useRef<Promise<GeolocationResult> | null>(null);
  const warmOptionsRef = useRef<Promise<AttendanceCheckOptions | undefined> | null>(null);
  const lastGeoErrorRef = useRef<number | null>(null);

  const hasEmployee = Boolean(user?.employee_id);
  const hasCompany = Boolean(user?.company_id);
  const scopeKey = deviceScopeKey(user?.company_id, user?.employee_id);

  const { data: method, isError: methodFailed, refetch: refetchMethod } = useQuery({
    queryKey: ['attendance-method'],
    queryFn: getAttendanceMethod,
    enabled: hasCompany && hasEmployee,
  });
  const { data: today, isError: todayFailed, isLoading: todayLoading, refetch: refetchToday } = useQuery({
    queryKey: ['attendance-today'],
    queryFn: getMyTodayAttendance,
    enabled: hasEmployee,
    refetchInterval: 60_000,
  });
  const deviceMode = method?.device_mode ?? 'none';
  const photoMode = method?.photo_mode ?? 'none';
  const { data: myDevices = EMPTY_DEVICES, refetch: refetchMyDevices } = useQuery({
    queryKey: ['attendance-my-devices', scopeKey],
    queryFn: getMyAttendanceDevices,
    enabled: hasEmployee && hasCompany && deviceMode !== 'none',
  });

  useEffect(() => {
    if (deviceMode === 'none') {
      setLocalDeviceId(null);
      return;
    }
    let active = true;
    void resolveRotation(scopeKey, async () => myDevices).catch(() => getEnrolledDeviceId(scopeKey)).then((id) => {
      if (active) setLocalDeviceId(id);
    });
    return () => {
      active = false;
    };
  }, [deviceMode, scopeKey, myDevices]);

  const matchedDevice = useMemo(
    () => (localDeviceId ? myDevices.find((d) => d.id === localDeviceId) ?? null : null),
    [localDeviceId, myDevices],
  );

  const tz = method?.timezone || FALLBACK_TZ;
  const needsLocation = (method?.geofence_mode ?? 'none') !== 'none';
  const showWifiHint = method?.network_mode === 'enforce' || method?.network_mode === 'warn';
  const record = today?.record ?? null;
  const state = deriveTodayState(record);
  const historyBasePath = location.pathname.startsWith('/portal') ? '/portal/attendance' : '/my/attendance';
  const historyHref = `${historyBasePath}#attendance-history`;
  const onMyAttendancePage =
    location.pathname === '/portal/attendance' || location.pathname === '/my/attendance';
  const profileSecurityHref = location.pathname.startsWith('/portal') ? '/portal/profile?section=security' : '/account';

  useEffect(() => {
    if (!feedback || feedback.tone === 'error') return;
    const id = setTimeout(() => setFeedback(null), 6000);
    return () => clearTimeout(id);
  }, [feedback]);

  useEffect(() => {
    if (!confirmingOut) return;
    const id = setTimeout(() => setConfirmingOut(false), 5000);
    return () => clearTimeout(id);
  }, [confirmingOut]);

  const refreshAttendance = useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
    void queryClient.invalidateQueries({ queryKey: ['attendance-my'] });
    void queryClient.invalidateQueries({ queryKey: ['attendance-my-devices'] });
  }, [queryClient]);

  const closeScanner = useCallback(() => {
    activeQrScanRef.current = null;
    setScanning(false);
    setScanErrorText('');
    setScanErrorKind(null);
    setClaiming(false);
    warmCoordsRef.current = null;
    warmOptionsRef.current = null;
  }, []);

  const succeed = useCallback((text: string) => {
    buzz([18, 40, 18]);
    setFeedback({ tone: 'success', text });
    refreshAttendance();
  }, [refreshAttendance]);

  const explain = useCallback((err: unknown, fallback: string): Feedback => {
    const raw =
      typeof err === 'object' && err !== null && 'response' in err
        ? ((err as { response?: { data?: { error?: string } } }).response?.data?.error ?? '')
        : '';
    const message = getErrorMessage(err, fallback);
    switch (classifyCheckInError(raw || message)) {
      case 'already-checked-in':
        refreshAttendance();
        return { tone: 'info', text: t('attendance.checkin.alreadyIn') };
      case 'stale-session':
        return { tone: 'error', text: message, href: historyHref, hrefLabel: t('attendance.checkin.viewHistory') };
      case 'outside-geofence':
        return { tone: 'error', text: message };
      case 'offsite-network':
        return {
          tone: 'error',
          text: t('attendance.checkin.offsiteSuffix', { message }),
        };
      case 'location-permission':
        if (lastGeoErrorRef.current === 2 || lastGeoErrorRef.current === 3) {
          return { tone: 'error', text: t('attendance.checkin.locationTimeout') };
        }
        return { tone: 'error', text: t('attendance.checkin.locationRequired') };
      case 'device-not-approved':
        return { tone: 'error', text: message };
      case 'photo-required':
        return { tone: 'error', text: message };
      case 'no-passkey':
        return { tone: 'error', text: message, href: profileSecurityHref, hrefLabel: t('attendance.checkin.addPasskey') };
      default:
        return { tone: 'error', text: message };
    }
  }, [historyHref, profileSecurityHref, refreshAttendance, t]);

  const enrollMut = useMutation({
    mutationFn: async (replace: boolean) => {
      const enroll = (raw: string) => enrollAttendanceDevice({
        public_key_raw: raw, device_label: detectDefaultDeviceLabel(),
      });
      if (replace) return enrollReplacementKey(scopeKey, enroll);
      const key = await getOrCreateDeviceKey(scopeKey);
      const device = await enroll(key.publicKeyRawB64Url);
      await setEnrolledDeviceId(device.id, scopeKey, device.public_key_raw);
      setLocalDeviceId(device.id);
      return device;
    },
    onSuccess: (device) => {
      void refetchMyDevices();
      setFeedback({
        tone: device.status === 'approved' ? 'success' : 'info',
        text:
          device.status === 'approved'
            ? t('attendance.device.enrolledApproved')
            : t('attendance.device.enrolledPending'),
      });
    },
    onError: (err) => {
      setFeedback({ tone: 'error', text: getErrorMessage(err, t('attendance.device.enrollFailed')) });
    },
  });

  const resolveCoords = useCallback(async (allowWarm: boolean, scan?: symbol): Promise<GeolocationCoordinates | null> => {
    if (allowWarm && warmCoordsRef.current) {
      const warm = await warmCoordsRef.current;
      if (scan && activeQrScanRef.current !== scan) return null;
      lastGeoErrorRef.current = warm.errorCode;
      if (warm.coords) return warm.coords;
      warmCoordsRef.current = null;
    }
    const fresh = await getGeolocationResult(needsLocation);
    if (scan && activeQrScanRef.current !== scan) return null;
    lastGeoErrorRef.current = fresh.errorCode;
    return fresh.coords;
  }, [needsLocation]);

  const buildCheckOptions = useCallback(
    async (
      purpose: 'check_in' | 'check_out',
      photoBase64?: string | null,
      expectedRecordId?: string | null,
    ): Promise<AttendanceCheckOptions | undefined> => {
      let activeDeviceId = localDeviceId;
      if (
        !activeDeviceId &&
        deviceMode !== 'none' &&
        method?.device_auto_approve_first &&
        myDevices.length === 0 &&
        isDeviceKeySupported()
      ) {
        try {
          const { publicKeyRawB64Url } = await getOrCreateDeviceKey(scopeKey);
          const enrolled = await enrollAttendanceDevice({
            public_key_raw: publicKeyRawB64Url,
            device_label: detectDefaultDeviceLabel(),
          });
          await setEnrolledDeviceId(enrolled.id, scopeKey, enrolled.public_key_raw);
          setLocalDeviceId(enrolled.id);
          activeDeviceId = enrolled.id;
          void refetchMyDevices();
        } catch {
          // Proceed cleanly; backend enforces policy if required
        }
      }

      let deviceProof;
      if (activeDeviceId && deviceMode !== 'none') {
        try {
          const challenge = await issueDeviceChallenge(purpose);
          const signed = await signDeviceChallenge(challenge, purpose, scopeKey);
          if (signed) deviceProof = signed;
        } catch {
          // Server will evaluate presence/absence of device_proof per policy
        }
      }

      if (!deviceProof && !photoBase64 && !expectedRecordId) return undefined;
      return {
        ...(deviceProof ? { device_proof: deviceProof } : {}),
        ...(photoBase64 ? { photo_base64: photoBase64 } : {}),
        ...(expectedRecordId ? { expected_record_id: expectedRecordId } : {}),
      };
    },
    [deviceMode, localDeviceId, method?.device_auto_approve_first, myDevices, refetchMyDevices, scopeKey],
  );

  const faceIdMut = useMutation({
    mutationFn: async (params: {
      challengeId: string;
      credential: AuthenticationResponseJSON;
      photoBase64?: string | null;
    }) => {
      const [coords, opts] = await Promise.all([
        resolveCoords(false),
        buildCheckOptions('check_in', params.photoBase64),
      ]);
      return opts
        ? checkInFaceId(params.challengeId, params.credential, coords?.latitude, coords?.longitude, opts)
        : checkInFaceId(params.challengeId, params.credential, coords?.latitude, coords?.longitude);
    },
    onSuccess: (rec) => {
      setPendingPhoto(null);
      succeed(t('attendance.checkin.checkedInAt', { time: formatZonedTime(rec.check_in_at, tz) }));
    },
    onError: (err) => {
      setPendingPhoto(null);
      buzz(120);
      setFeedback(explain(err, t('attendance.checkin.faceIdFailed')));
    },
  });

  const qrMut = useMutation({
    mutationFn: async ({ token, photoBase64, scan }: {
      token: string; photoBase64?: string | null; scan?: symbol;
    }) => {
      if (scan && activeQrScanRef.current !== scan) return null;
      const warmedOptions = photoBase64 ? null : warmOptionsRef.current;
      if (!photoBase64) warmOptionsRef.current = null;
      const optsPromise = photoBase64
        ? buildCheckOptions('check_in', photoBase64)
        : (warmedOptions ?? buildCheckOptions('check_in'));
      const [coords, opts] = await Promise.all([
        resolveCoords(true, scan),
        optsPromise,
      ]);
      // Closing can still cancel the scan while local proofs are being prepared.
      // It cannot undo a request that has already been sent.
      if (scan && activeQrScanRef.current !== scan) return null;
      return opts
        ? checkInQr(token, coords?.latitude, coords?.longitude, opts)
        : checkInQr(token, coords?.latitude, coords?.longitude);
    },
    onSuccess: (rec) => {
      if (!rec) return;
      setScanning(false);
      setPendingPhoto(null);
      setScanErrorText('');
      setScanErrorKind(null);
      succeed(t('attendance.checkin.checkedInAt', { time: formatZonedTime(rec.check_in_at, tz) }));
    },
    onError: (err, variables) => {
      setPendingPhoto(null);
      if (variables.scan && activeQrScanRef.current !== variables.scan) return;
      buzz(120);
      const detail = explain(err, t('attendance.scan.checkInFailed'));
      const rawMsg =
        typeof err === 'object' && err !== null && 'response' in err
          ? ((err as { response?: { data?: { error?: string } } }).response?.data?.error ?? '')
          : '';
      const kind = classifyCheckInError(rawMsg || detail.text);
      if (detail.tone === 'info' || kind === 'stale-session') {
        closeScanner();
        setFeedback(detail);
        refreshAttendance();
      } else {
        setScanErrorKind(kind);
        setScanErrorText(detail.text);
        setFeedback(detail);
      }
    },
  });

  const qrFaceIdMut = useMutation({
    mutationFn: async (params: {
      token: string;
      challengeId: string;
      credential: AuthenticationResponseJSON;
      photoBase64?: string | null;
    }) => {
      const warmedOptions = params.photoBase64 ? null : warmOptionsRef.current;
      if (!params.photoBase64) warmOptionsRef.current = null;
      const optsPromise = params.photoBase64
        ? buildCheckOptions('check_in', params.photoBase64)
        : (warmedOptions ?? buildCheckOptions('check_in'));
      const [coords, opts] = await Promise.all([
        resolveCoords(true),
        optsPromise,
      ]);
      return checkInQrFaceId(
        params.token,
        params.challengeId,
        params.credential,
        coords?.latitude,
        coords?.longitude,
        opts,
      );
    },
    onSuccess: (rec) => {
      setPendingQrToken(null);
      setPendingPhoto(null);
      succeed(t('attendance.checkin.checkedInAt', { time: formatZonedTime(rec.check_in_at, tz) }));
    },
    onError: (err) => {
      setPendingQrToken(null);
      setPendingPhoto(null);
      buzz(120);
      setFeedback(explain(err, t('attendance.checkin.faceIdFailed')));
    },
  });

  const checkOutMut = useMutation({
    mutationFn: async (params: { photoBase64?: string | null; expectedRecordId?: string | null }) => {
      const [coords, opts] = await Promise.all([
        resolveCoords(false),
        buildCheckOptions('check_out', params.photoBase64, params.expectedRecordId),
      ]);
      return opts
        ? checkOut(coords?.latitude, coords?.longitude, opts)
        : checkOut(coords?.latitude, coords?.longitude);
    },
    onSuccess: (rec) => {
      setConfirmingOut(false);
      setPendingPhoto(null);
      buzz([18, 40, 18]);
      setFeedback({ tone: 'success', text: t('attendance.checkin.checkedOutAt', { time: formatZonedTime(rec.check_out_at, tz) }) });
      refreshAttendance();
    },
    onError: (err) => {
      setConfirmingOut(false);
      setPendingPhoto(null);
      buzz(120);
      setFeedback(explain(err, t('attendance.checkin.checkOutFailed')));
    },
  });

  const [ceremonyBusy, setCeremonyBusy] = useState(false);

  const runFaceIdCeremony = async (qrToken?: string) => {
    setCeremonyBusy(true);
    try {
      const { challenge_id, options } = await beginFaceIdCheckIn();
      const credential = await getPasskeyCredential(options.publicKey);
      if (photoMode !== 'none') {
        setPendingQrToken(null);
        setPendingPhoto(
          qrToken
            ? { kind: 'qr_face_id', token: qrToken, challengeId: challenge_id, credential }
            : { kind: 'face_id', challengeId: challenge_id, credential },
        );
      } else if (qrToken) {
        qrFaceIdMut.mutate({ token: qrToken, challengeId: challenge_id, credential });
      } else {
        faceIdMut.mutate({ challengeId: challenge_id, credential });
      }
    } catch (err) {
      buzz(120);
      setPendingQrToken(null);
      setFeedback(explain(err, t('attendance.checkin.faceIdFailed')));
    } finally {
      setCeremonyBusy(false);
    }
  };

  const handlePhotoConfirmed = (photoBase64: string | null) => {
    if (!pendingPhoto) return;
    if (pendingPhoto.kind === 'qr') {
      qrMut.mutate({ token: pendingPhoto.token, photoBase64 });
    } else if (pendingPhoto.kind === 'face_id') {
      faceIdMut.mutate({
        challengeId: pendingPhoto.challengeId,
        credential: pendingPhoto.credential,
        photoBase64,
      });
    } else if (pendingPhoto.kind === 'qr_face_id') {
      qrFaceIdMut.mutate({
        token: pendingPhoto.token,
        challengeId: pendingPhoto.challengeId,
        credential: pendingPhoto.credential,
        photoBase64,
      });
    } else if (pendingPhoto.kind === 'check_out') {
      checkOutMut.mutate({ photoBase64, expectedRecordId: pendingPhoto.expectedRecordId });
    }
  };

  const submitting =
    ceremonyBusy ||
    claiming ||
    faceIdMut.isPending ||
    qrMut.isPending ||
    qrFaceIdMut.isPending ||
    checkOutMut.isPending ||
    enrollMut.isPending;

  const handleCheckIn = () => {
    setFeedback(null);
    lastGeoErrorRef.current = null;
    if (!method) return;
    if (method.method === 'face_id') {
      void runFaceIdCeremony();
    } else {
      activeQrScanRef.current = Symbol();
      warmCoordsRef.current = needsLocation ? getGeolocationResult(true) : null;
      warmOptionsRef.current = buildCheckOptions('check_in');
      setScanErrorText('');
      setScanErrorKind(null);
      setScanning(true);
    }
  };

  const [rotateMenuOpen, setRotateMenuOpen] = useState(false);

  const handleCheckOutClick = () => {
    const expectedRecordId = record?.id;
    if (photoMode !== 'none') {
      setPendingPhoto({ kind: 'check_out', expectedRecordId });
      return;
    }
    if (!confirmingOut) {
      setConfirmingOut(true);
      return;
    }
    checkOutMut.mutate({ photoBase64: null, expectedRecordId });
  };

  // ── Blocking states ────────────────────────────────────────────────────────

  if (user && !user.employee_id) {
    return (
      <Shell>
        <div className="flex items-start gap-3">
          <AlertCircle className="w-5 h-5 text-amber-300 shrink-0 mt-0.5" />
          <div>
            <h2 className="font-semibold">{t('attendance.checkin.notSetUpTitle')}</h2>
            <p className="text-sm text-white/75 mt-1">
              {t('attendance.checkin.notSetUpBody')}
            </p>
          </div>
        </div>
      </Shell>
    );
  }

  // Never offer a check-in button on a failed fetch: showing "Not checked in"
  // when we don't know invites a second attempt that fails as a duplicate.
  if (todayFailed || methodFailed) {
    return (
      <Shell>
        <div className="flex items-start gap-3 mb-4">
          <AlertCircle className="w-5 h-5 text-amber-300 shrink-0 mt-0.5" />
          <div>
            <h2 className="font-semibold">{t('attendance.checkin.loadFailedTitle')}</h2>
            <p className="text-sm text-white/75 mt-1">
              {t('attendance.checkin.loadFailedBody')}
            </p>
          </div>
        </div>
        <button
          onClick={() => {
            if (todayFailed) void refetchToday();
            if (methodFailed) void refetchMethod();
          }}
          className="w-full min-h-12 rounded-lg bg-white hover:bg-zinc-100 text-[var(--hero-cta-fg)] font-semibold flex items-center justify-center gap-2 active:scale-[0.99] transition-colors"
        >
          <RefreshCw className="w-4 h-4" /> {t('common.retry')}
        </button>
      </Shell>
    );
  }

  return (
    <>
      <Shell>
        <CheckInClockDisplay
          state={state}
          record={record}
          tz={tz}
          method={method}
        />

        {today?.schedule && (
          <div className="mt-3 text-sm text-white">
            {today.schedule.mode === 'open' && t('attendance.shifts.flexibleHours')}
            {today.schedule.mode === 'off' && t('attendance.shifts.modeOff')}
            {today.schedule.mode === 'shift' && (
              <>
                <p>{today.schedule.start_time.slice(0, 5)}–{today.schedule.end_time.slice(0, 5)}
                  {today.schedule.overnight && <> ({t('attendance.shifts.nextDay')})</>}
                </p>
                {today.schedule.outside_hours && (state === 'not-checked-in' || state === 'absent') && (
                  <p>{t('attendance.shifts.outsideHours')}</p>
                )}
              </>
            )}
          </div>
        )}

        {/* Absent notice */}
        {state === 'absent' && (
          <div className="mt-4 flex items-start gap-2 rounded-lg bg-amber-400/15 border border-amber-300/30 px-3 py-2.5 text-sm text-amber-100">
            <TriangleAlert className="w-4 h-4 mt-0.5 shrink-0" />
            <span>{t('attendance.checkin.absentNotice')}</span>
          </div>
        )}

        {/* Inline persistent error/info feedback on the card */}
        {feedback && feedback.tone === 'error' && (
          <div
            role="alert"
            className="mt-4 flex items-start gap-2.5 rounded-lg bg-red-950/60 border border-red-300/30 px-3.5 py-3 text-sm text-red-100"
          >
            <AlertCircle className="w-4 h-4 mt-0.5 shrink-0 text-red-300" />
            <div className="flex-1 min-w-0">
              <p className="break-words">{feedback.text}</p>
              {feedback.href && (
                <Link
                  to={feedback.href}
                  onClick={() => {
                    if (onMyAttendancePage && typeof document !== 'undefined') {
                      document.getElementById('attendance-history')?.scrollIntoView({ behavior: 'smooth' });
                    }
                  }}
                  className="inline-flex min-h-11 sm:min-h-0 items-center mt-1 font-semibold text-white underline underline-offset-2"
                >
                  {feedback.hrefLabel}
                </Link>
              )}
            </div>
            <button
              type="button"
              onClick={() => setFeedback(null)}
              aria-label={t('attendance.checkin.dismiss')}
              className="min-h-11 min-w-11 sm:min-h-8 sm:min-w-8 -mr-2 -my-2 inline-flex items-center justify-center rounded-lg text-red-200 hover:text-white hover:bg-white/10 shrink-0"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* Action */}
        <div className="mt-5 space-y-2.5">
          {state === 'checked-in' ? (
            <div className="flex items-center gap-2">
              <button
                onClick={handleCheckOutClick}
                disabled={submitting}
                className={`flex-1 min-h-12 rounded-lg font-semibold flex items-center justify-center gap-2.5 transition-colors active:scale-[0.99] disabled:opacity-60 ${
                  confirmingOut ? 'bg-amber-300 text-amber-950' : 'bg-white/10 text-white border border-white/20 hover:bg-white/15'
                }`}
              >
                {checkOutMut.isPending
                  ? <><Spinner /> {t('attendance.checkin.checkingOut')}</>
                  : confirmingOut
                    ? <><LogOut className="w-5 h-5" /> {t('attendance.checkin.tapToConfirm')}</>
                    : <><LogOut className="w-5 h-5" /> {t('attendance.checkin.checkOut')}</>}
              </button>
              {confirmingOut && !submitting && (
                <button
                  type="button"
                  onClick={() => setConfirmingOut(false)}
                  aria-label={t('common.cancel')}
                  className="min-h-12 min-w-12 rounded-lg bg-white/10 hover:bg-white/20 border border-white/20 text-white flex items-center justify-center shrink-0"
                >
                  <X className="w-4 h-4" aria-hidden="true" />
                </button>
              )}
            </div>
          ) : state === 'checked-out' ? (
            <div className="space-y-2">
              <div className="w-full min-h-12 rounded-lg bg-white/10 border border-white/15 flex items-center justify-center gap-2 text-sm font-medium text-white/90">
                <CheckCircle2 className="w-5 h-5 text-emerald-300" /> {t('attendance.checkin.allDone')}
              </div>
              {method?.allow_split_shifts && (
                <button
                  type="button"
                  onClick={handleCheckIn}
                  disabled={submitting || todayLoading}
                  className="w-full min-h-11 rounded-lg bg-white hover:bg-zinc-100 text-[var(--hero-cta-fg)] text-sm font-semibold flex items-center justify-center gap-2 transition-colors active:scale-[0.99] disabled:opacity-60"
                >
                  {faceIdMut.isPending || qrFaceIdMut.isPending || ceremonyBusy
                    ? <><Spinner dark /> {t('attendance.checkin.checkingIn')}</>
                    : <><LogIn className="w-4 h-4" /> {t('attendance.checkin.checkInAgainSplitShift')}</>}
                </button>
              )}
            </div>
          ) : (
            <button
              onClick={handleCheckIn}
              disabled={submitting || todayLoading || !method}
              className="w-full min-h-12 rounded-lg bg-white hover:bg-zinc-100 text-[var(--hero-cta-fg)] text-base font-semibold flex items-center justify-center gap-2.5 transition-colors active:scale-[0.99] disabled:opacity-60 disabled:active:scale-100"
            >
              {faceIdMut.isPending || qrFaceIdMut.isPending || ceremonyBusy
                ? <><Spinner dark /> {t('attendance.checkin.checkingIn')}</>
                : !method || todayLoading
                  ? <><Spinner dark /> {t('common.loading')}</>
                  : method.method === 'face_id'
                    ? <><Fingerprint className="w-5 h-5" /> {t('attendance.checkin.checkInFaceId')}</>
                    : method.method === 'qr_and_face_id'
                      ? <><ScanLine className="w-5 h-5" /> {t('attendance.checkin.checkInQrFaceId')}</>
                      : <><ScanLine className="w-5 h-5" /> {t('attendance.checkin.checkIn')}</>}
            </button>
          )}

          {method && state !== 'checked-out' && (
            <button
              type="button"
              onClick={() => setKioskPassOpen(true)}
              disabled={submitting}
              className="w-full min-h-11 rounded-lg bg-white/10 hover:bg-white/15 border border-white/15 text-xs font-medium text-white/90 flex items-center justify-center gap-2 transition-colors disabled:opacity-50"
            >
              <QrCode className="w-3.5 h-3.5" />
              {state === 'checked-in'
                ? t('attendance.kioskPass.showCheckOut')
                : t('attendance.kioskPass.showCheckIn')}
            </button>
          )}
        </div>

        {/* Bound device & verification hints */}
        {state !== 'checked-out' && (needsLocation || showWifiHint || deviceMode !== 'none' || photoMode !== 'none') && (
          <div className="mt-3 space-y-2">
            {(needsLocation || showWifiHint || photoMode !== 'none') && (
              <div className="flex flex-wrap items-center justify-center gap-1.5 sm:gap-x-4 sm:gap-y-1 text-[11px] text-white/75">
                {needsLocation && (
                  <span className="inline-flex items-center gap-1 rounded-full bg-white/10 sm:bg-transparent px-2 py-0.5 sm:p-0">
                    <MapPin className="w-3 h-3 shrink-0" />
                    <span className="sm:hidden">GPS</span>{/* i18n-ok: universal acronym */}
                    <span className="hidden sm:inline">
                      {method?.geofence_mode === 'enforce'
                        ? t('attendance.checkin.locationEnforced')
                        : t('attendance.checkin.locationRecorded')}
                    </span>
                  </span>
                )}
                {showWifiHint && (
                  <span className="inline-flex items-center gap-1 rounded-full bg-white/10 sm:bg-transparent px-2 py-0.5 sm:p-0">
                    <Wifi className="w-3 h-3 shrink-0" />
                    <span className="sm:hidden">{t('attendance.network.title')}</span>
                    <span className="hidden sm:inline">{t('attendance.checkin.networkHint')}</span>
                  </span>
                )}
                {photoMode !== 'none' && (
                  <span className="inline-flex items-center gap-1 rounded-full bg-white/10 sm:bg-transparent px-2 py-0.5 sm:p-0">
                    <Camera className="w-3 h-3 shrink-0" />
                    {photoMode === 'required'
                      ? t('attendance.photo.requiredHint')
                      : t('attendance.photo.optionalHint')}
                  </span>
                )}
              </div>
            )}

            {deviceMode !== 'none' && isDeviceKeySupported() && (
              <div className="rounded-xl bg-black/20 border border-white/10 px-3 py-2 text-xs">
                {matchedDevice?.status === 'approved' ? (
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="inline-flex items-center gap-1.5 text-emerald-200 min-w-0">
                        <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                        <span className="break-words min-w-0">
                          {t('attendance.device.trustedBadge', { label: matchedDevice.device_label })}
                        </span>
                      </span>
                      <button
                        type="button"
                        onClick={() => setRotateMenuOpen((v) => !v)}
                        aria-expanded={rotateMenuOpen}
                        className="min-h-11 sm:min-h-8 px-2.5 -mr-1.5 rounded-lg text-white/80 hover:text-white hover:bg-white/10 font-medium shrink-0"
                      >
                        {t('common.more')}
                      </button>
                    </div>
                    {rotateMenuOpen && (
                      <button
                        type="button"
                        onClick={() => {
                          setRotateMenuOpen(false);
                          enrollMut.mutate(true);
                        }}
                        disabled={enrollMut.isPending}
                        className="w-full min-h-11 sm:min-h-9 rounded-lg bg-white/10 hover:bg-white/15 px-3 font-semibold text-white text-center"
                      >
                        {t('attendance.device.rotateKey')}
                      </button>
                    )}
                  </div>
                ) : matchedDevice?.status === 'pending' ? (
                  <span className="inline-flex items-center gap-1.5 text-amber-200 py-1">
                    <ShieldAlert className="w-3.5 h-3.5 shrink-0" />
                    {t('attendance.device.pendingBadge')}
                  </span>
                ) : matchedDevice?.status === 'revoked' ? (
                  <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
                    <span className="inline-flex items-center gap-1.5 text-red-200 min-w-0">
                      <ShieldAlert className="w-3.5 h-3.5 shrink-0" />
                      <span className="break-words">{t('attendance.device.revokedBadge')}</span>
                    </span>
                    <button
                      type="button"
                      onClick={() => enrollMut.mutate(true)}
                      disabled={enrollMut.isPending}
                      className="min-h-11 sm:min-h-8 rounded-lg bg-white/15 hover:bg-white/25 px-3 font-semibold text-white shrink-0"
                    >
                      {t('attendance.device.reEnrollButton')}
                    </button>
                  </div>
                ) : (
                  <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
                    <span className="inline-flex items-center gap-1.5 text-white/80 min-w-0">
                      <Smartphone className="w-3.5 h-3.5 shrink-0" />
                      <span className="break-words">
                        {deviceMode === 'enforce'
                          ? t('attendance.device.unboundEnforced')
                          : t('attendance.device.unboundWarn')}
                      </span>
                    </span>
                    <button
                      type="button"
                      onClick={() => enrollMut.mutate(false)}
                      disabled={enrollMut.isPending}
                      className="min-h-11 sm:min-h-8 rounded-lg bg-white/15 hover:bg-white/25 px-3 font-semibold text-white shrink-0"
                    >
                      {t('attendance.device.enrollButton')}
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </Shell>

      {/* Success / Info feedback pill */}
      {feedback && feedback.tone !== 'error' && (
        <div
          role="status"
          className="animate-slide-up-sm fixed inset-x-4 z-[70] mx-auto max-w-md bottom-[calc(4.75rem+env(safe-area-inset-bottom))] md:bottom-6"
        >
          <div className={`flex items-center gap-2.5 rounded-lg border border-black/10 px-4 py-2.5 text-sm text-white shadow-md ${
            feedback.tone === 'success' ? 'bg-emerald-700' : 'bg-[var(--hero-surface)]'
          }`}>
            <CheckCircle2 className="w-4 h-4 shrink-0" />
            <span className="flex-1 min-w-0 break-words">{feedback.text}</span>
            {feedback.href && (
              <Link to={feedback.href} className="inline-flex min-h-11 sm:min-h-0 items-center px-1 font-semibold underline underline-offset-2 shrink-0">
                {feedback.hrefLabel}
              </Link>
            )}
          </div>
        </div>
      )}

      {scanning && (
        <QrScanSheet
          busy={claiming || qrMut.isPending || qrFaceIdMut.isPending}
          errorText={scanErrorText}
          errorHint={
            scanErrorKind === 'expired-code'
              ? t('attendance.qr.expiredKeepScanning')
              : undefined
          }
          onRetryScan={() => {
            warmOptionsRef.current = null;
            setScanErrorText('');
            setScanErrorKind(null);
          }}
          onClose={closeScanner}
          onCameraReady={() => {
            if (needsLocation && !warmCoordsRef.current) {
              warmCoordsRef.current = getGeolocationResult(true);
            }
            if (!warmOptionsRef.current) {
              warmOptionsRef.current = buildCheckOptions('check_in');
            }
          }}
          onToken={(token) => {
            const scan = activeQrScanRef.current;
            if (!scan) return;
            setScanErrorText('');
            setScanErrorKind(null);
            void (async () => {
              setClaiming(true);
              try {
                await claimQrToken(token);
              } catch (err) {
                if (activeQrScanRef.current !== scan) return;
                buzz(120);
                const detail = explain(err, t('attendance.scan.checkInFailed'));
                const raw =
                  typeof err === 'object' && err !== null && 'response' in err
                    ? ((err as { response?: { data?: { error?: string } } }).response?.data?.error ?? '')
                    : '';
                const kind = classifyCheckInError(raw || detail.text);
                if (detail.tone === 'info' || kind === 'stale-session') {
                  closeScanner();
                  setFeedback(detail);
                  refreshAttendance();
                } else {
                  setScanErrorKind(kind);
                  setScanErrorText(detail.text);
                  setFeedback(detail);
                }
                return;
              } finally {
                if (activeQrScanRef.current === scan) setClaiming(false);
              }
              if (activeQrScanRef.current !== scan) return;
              if (method?.method === 'qr_and_face_id') {
                setScanning(false);
                setPendingQrToken(token);
              } else if (photoMode !== 'none') {
                setScanning(false);
                setPendingPhoto({ kind: 'qr', token });
              } else {
                qrMut.mutate({ token, scan });
              }
            })();
          }}
        />
      )}

      <QrFaceIdStepModal
        open={Boolean(pendingQrToken)}
        submitting={submitting}
        hasToken={Boolean(pendingQrToken)}
        onConfirm={() => pendingQrToken && void runFaceIdCeremony(pendingQrToken)}
        onClose={() => setPendingQrToken(null)}
      />

      <LivePhotoCaptureModal
        open={Boolean(pendingPhoto)}
        title={
          pendingPhoto?.kind === 'check_out'
            ? t('attendance.photo.checkOutTitle')
            : t('attendance.photo.checkInTitle')
        }
        description={
          photoMode === 'required'
            ? t('attendance.photo.requiredDescription')
            : t('attendance.photo.optionalDescription')
        }
        required={state !== 'checked-in' && pendingPhoto?.kind !== 'check_out' && photoMode === 'required'}
        submitting={submitting}
        onConfirm={handlePhotoConfirmed}
        onCancel={() => {
          setPendingPhoto(null);
          setConfirmingOut(false);
        }}
      />

      <PersonalKioskPassModal
        open={kioskPassOpen}
        onClose={() => setKioskPassOpen(false)}
        hasOpenSession={state === 'checked-in'}
        deviceMode={deviceMode}
        scopeKey={scopeKey}
      />
    </>
  );
}
