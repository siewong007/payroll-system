import { useCallback, useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate } from 'react-router';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import { Camera, Fingerprint, Loader2 } from 'lucide-react';
import { beginFaceIdCheckIn, checkInQr, checkInQrFaceId, claimQrToken, enrollAttendanceDevice, getAttendanceMethod, getMyAttendanceDevices, issueDeviceChallenge, type AttendanceCheckOptions, type AttendanceMethodResponse } from '@/api/attendance';
import { useAuth } from '@/context/AuthContext';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { LivePhotoCaptureModal } from '@/components/attendance/LivePhotoCaptureModal';
import { classifyCheckInError, getGeolocationResult } from '@/lib/attendance';
import { detectDefaultDeviceLabel, deviceScopeKey, getEnrolledDeviceId, getOrCreateDeviceKey, isDeviceKeySupported, resolveRotation, enrollReplacementKey, setEnrolledDeviceId, signDeviceChallenge } from '@/lib/deviceKey';
import { getErrorMessage, translateServerMessage } from '@/lib/utils';
import { hasOnlyEmployeeRole } from '@/lib/roles';
import { getPasskeyCredential, type AuthenticationResponseJSON } from '@/lib/webauthn';
import { type CheckInApiError, PENDING_QR_TOKEN_KEY, type State, extractTokenParam, readInitialScanToken } from './attendanceScanUtils';
import { AttendanceScanStatusCard } from './AttendanceScanStatusCard';

export function AttendanceScanPage() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const location = useLocation();
  const navigate = useNavigate();
  const { isAuthenticated, isLoading: authLoading, user } = useAuth();
  const [token] = useState<string | null>(() =>
    readInitialScanToken(location.hash, location.search),
  );

  const [state, setState] = useState<State>(token ? 'authenticating' : 'no-token');
  const [error, setError] = useState('');
  const [record, setRecord] = useState<{ check_in_at: string } | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [methodMeta, setMethodMeta] = useState<AttendanceMethodResponse | null>(null);
  const [pendingCred, setPendingCred] = useState<{
    challengeId: string;
    credential: AuthenticationResponseJSON;
  } | null>(null);
  const [geoCoords, setGeoCoords] = useState<{ latitude?: number; longitude?: number; errorCode: number | null }>({
    errorCode: null,
  });
  const [photoModalOpen, setPhotoModalOpen] = useState(false);
  const [submittingAction, setSubmittingAction] = useState(false);
  const [enrollingDevice, setEnrollingDevice] = useState(false);
  const [enrollPending, setEnrollPending] = useState(false);
  const tRef = useRef(t);
  useEffect(() => {
    tRef.current = t;
  }, [t]);
  const inflightKeyRef = useRef<string | null>(null);

  const portalOnly = hasOnlyEmployeeRole(user);
  const attendanceHref = portalOnly ? '/portal/attendance' : '/my/attendance';
  const fallbackHref = portalOnly ? '/portal/attendance' : '/';

  const userId = user?.id;
  const userEmployeeId = user?.employee_id;
  const companyId = user?.company_id;
  const mustChangePassword = user?.must_change_password;
  const scopeKey = deviceScopeKey(companyId, userEmployeeId);

  const buildScanOptions = useCallback(
    async (
      method: AttendanceMethodResponse | null,
      photoBase64?: string | null,
    ): Promise<AttendanceCheckOptions | undefined> => {
      let deviceProof;
      if (method && (method.device_mode ?? 'none') !== 'none' && isDeviceKeySupported()) {
        let deviceId = await getEnrolledDeviceId(scopeKey);
        if (!deviceId && method.device_auto_approve_first) {
          try {
            const existing = await getMyAttendanceDevices();
            if (existing.length === 0) {
              const { publicKeyRawB64Url } = await getOrCreateDeviceKey(scopeKey);
              const enrolled = await enrollAttendanceDevice({
                public_key_raw: publicKeyRawB64Url,
                device_label: detectDefaultDeviceLabel(),
              });
              await setEnrolledDeviceId(enrolled.id, scopeKey, enrolled.public_key_raw);
              deviceId = enrolled.id;
            }
          } catch {
            // Proceed; server checks policy
          }
        }
        if (deviceId) {
          try {
            const challenge = await issueDeviceChallenge('check_in');
            const proof = await signDeviceChallenge(challenge, 'check_in', scopeKey);
            if (proof) deviceProof = proof;
          } catch {
            // Server handles missing proof according to device_mode
          }
        }
      }
      if (!deviceProof && !photoBase64) return undefined;
      return {
        ...(deviceProof ? { device_proof: deviceProof } : {}),
        ...(photoBase64 ? { photo_base64: photoBase64 } : {}),
      };
    },
    [scopeKey],
  );

  const applyCheckInError = useCallback(
    (e: unknown, errorCode: number | null) => {
      const err = e as CheckInApiError;
      const raw = err.response?.data?.error;
      const message = getErrorMessage(e, tRef.current('attendance.scan.checkInFailed'));
      setError(message);

      switch (classifyCheckInError(raw ?? message)) {
        case 'already-checked-in':
          try {
            sessionStorage.removeItem(PENDING_QR_TOKEN_KEY);
          } catch {
            // Ignore
          }
          setState('already-checked-in');
          void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
          void queryClient.invalidateQueries({ queryKey: ['attendance-my'] });
          break;
        case 'outside-geofence':
          setState('outside-geofence');
          break;
        case 'offsite-network':
          setState('offsite-network');
          break;
        case 'device-not-approved':
          setState('device-not-approved');
          break;
        case 'photo-required':
          setState('photo-required');
          break;
        case 'expired-code':
          try {
            sessionStorage.removeItem(PENDING_QR_TOKEN_KEY);
          } catch {
            // Ignore
          }
          setState('expired-code');
          break;
        case 'stale-session':
          setState('stale-session');
          break;
        case 'location-permission':
          if (errorCode === 2 || errorCode === 3) {
            setError(tRef.current('attendance.checkin.locationTimeout'));
          }
          setState('location-required');
          break;
        default:
          setState('error');
      }
    },
    [queryClient],
  );

  useEffect(() => {
    if (!token) {
      setState('no-token');
      return;
    }
    if (
      typeof window !== 'undefined' &&
      (extractTokenParam(window.location.hash) || extractTokenParam(window.location.search))
    ) {
      window.history.replaceState(null, '', window.location.pathname);
    }
    if (authLoading) {
      setState('authenticating');
      return;
    }

    if (!isAuthenticated) {
      try {
        sessionStorage.setItem(PENDING_QR_TOKEN_KEY, token);
      } catch {
        // Ignore storage restrictions
      }
      navigate(`/login?redirect=${encodeURIComponent('/attendance/scan')}`, { replace: true });
      return;
    }

    if (mustChangePassword) {
      navigate('/change-password', { replace: true });
      return;
    }

    if (!userEmployeeId) {
      setState('no-employee');
      setError(tRef.current('attendance.scan.noEmployeeProfile'));
      return;
    }

    let cancelled = false;
    const checkInKey = `${token}:${userId ?? ''}:${attempt}`;
    if (inflightKeyRef.current === checkInKey) return;
    inflightKeyRef.current = checkInKey;

    const executeCheckIn = async () => {
      try {
        // Reserve before loading policy, but attach the rejection handler
        // immediately in case the claim answers before the policy request.
        const claimPromise = claimQrToken(token).then(
          () => ({ ok: true } as const),
          (error: unknown) => ({ ok: false, error } as const),
        );

        let method: AttendanceMethodResponse;
        try {
          method = await getAttendanceMethod();
        } catch (error: unknown) {
          if (!cancelled) applyCheckInError(error, null);
          return;
        }
        if (cancelled) return;
        setMethodMeta(method);
        const needsLocation = method.geofence_mode !== 'none';
        const claim = await claimPromise;
        if (cancelled) return;
        if (!claim.ok) {
          applyCheckInError(claim.error, null);
          return;
        }
        setState(needsLocation ? 'locating' : 'checking-in');
        const geo = await getGeolocationResult(needsLocation);
        if (cancelled) return;
        setGeoCoords({
          latitude: geo.coords?.latitude,
          longitude: geo.coords?.longitude,
          errorCode: geo.errorCode,
        });

        if (method.method === 'qr_and_face_id') {
          setState('needs-face-id');
          return;
        }
        if ((method.photo_mode ?? 'none') !== 'none') {
          setState('needs-photo');
          setPhotoModalOpen(true);
          return;
        }

        setState('checking-in');
        try {
          const opts = await buildScanOptions(method, null);
          if (cancelled) return;
          const result = opts
            ? await checkInQr(token, geo.coords?.latitude, geo.coords?.longitude, opts)
            : await checkInQr(token, geo.coords?.latitude, geo.coords?.longitude);
          if (cancelled) return;
          try {
            sessionStorage.removeItem(PENDING_QR_TOKEN_KEY);
          } catch {
            // Ignore storage restrictions
          }
          setRecord(result);
          setState('success');
          void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
          void queryClient.invalidateQueries({ queryKey: ['attendance-my'] });
        } catch (e: unknown) {
          if (cancelled) return;
          applyCheckInError(e, geo.errorCode);
        }
      } finally {
        if (inflightKeyRef.current === checkInKey) {
          inflightKeyRef.current = null;
        }
      }
    };

    void executeCheckIn();
    return () => {
      cancelled = true;
      if (inflightKeyRef.current === checkInKey) {
        inflightKeyRef.current = null;
      }
    };
  }, [
    token,
    authLoading,
    isAuthenticated,
    navigate,
    userId,
    userEmployeeId,
    mustChangePassword,
    queryClient,
    attempt,
    applyCheckInError,
    buildScanOptions,
  ]);

  const submitScannedCheckIn = async (
    photoBase64: string | null,
    faceIdData?: { challengeId: string; credential: AuthenticationResponseJSON } | null,
  ) => {
    if (!token) return;
    setSubmittingAction(true);
    setState('checking-in');
    try {
      const opts = await buildScanOptions(methodMeta, photoBase64);
      const result = faceIdData
        ? await checkInQrFaceId(
            token,
            faceIdData.challengeId,
            faceIdData.credential,
            geoCoords.latitude,
            geoCoords.longitude,
            opts,
          )
        : opts
          ? await checkInQr(token, geoCoords.latitude, geoCoords.longitude, opts)
          : await checkInQr(token, geoCoords.latitude, geoCoords.longitude);
      setPhotoModalOpen(false);
      setPendingCred(null);
      try {
        sessionStorage.removeItem(PENDING_QR_TOKEN_KEY);
      } catch {
        // Ignore
      }
      setRecord(result);
      setState('success');
      void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
      void queryClient.invalidateQueries({ queryKey: ['attendance-my'] });
    } catch (e) {
      setPhotoModalOpen(false);
      setPendingCred(null);
      applyCheckInError(e, geoCoords.errorCode);
    } finally {
      setSubmittingAction(false);
    }
  };

  const handleFaceIdConfirm = async () => {
    if (!token) return;
    setSubmittingAction(true);
    try {
      const { challenge_id, options } = await beginFaceIdCheckIn();
      const credential = await getPasskeyCredential(options.publicKey);
      if ((methodMeta?.photo_mode ?? 'none') !== 'none') {
        setPendingCred({ challengeId: challenge_id, credential });
        setState('needs-photo');
        setPhotoModalOpen(true);
        setSubmittingAction(false);
        return;
      }
      await submitScannedCheckIn(null, { challengeId: challenge_id, credential });
    } catch (e) {
      setSubmittingAction(false);
      applyCheckInError(e, geoCoords.errorCode);
    }
  };

  const handleEnrollThisDevice = async () => {
    setEnrollingDevice(true);
    try {
      const existing = await getMyAttendanceDevices();
      const localId = await resolveRotation(scopeKey, async () => existing);
      const replace = existing.some(d => d.id === localId && d.status === 'revoked');
      const enroll = (raw: string) => enrollAttendanceDevice({
        public_key_raw: raw, device_label: detectDefaultDeviceLabel(),
      });
      const enrolled = replace
        ? await enrollReplacementKey(scopeKey, enroll)
        : await enroll((await getOrCreateDeviceKey(scopeKey)).publicKeyRawB64Url);
      if (!replace) await setEnrolledDeviceId(enrolled.id, scopeKey, enrolled.public_key_raw);
      if (enrolled.status === 'approved') {
        setEnrollPending(false);
        setAttempt((n) => n + 1);
      } else {
        setEnrollPending(true);
        setError(t('attendance.device.enrolledPending'));
      }
    } catch (e) {
      setError(getErrorMessage(e, t('attendance.device.enrollFailed')));
    } finally {
      setEnrollingDevice(false);
    }
  };

  const retry = () => {
    setEnrollPending(false);
    setAttempt((n) => n + 1);
  };

  return (
    <main className="theme-portal festive-shell relative z-[1] min-h-[100dvh] bg-[var(--background)] text-[var(--foreground)] flex items-center justify-center px-4 py-6 pt-[max(1.5rem,env(safe-area-inset-top))] pb-[max(1.5rem,env(safe-area-inset-bottom))]">
      <div className="w-full max-w-sm">

        {/* Logo */}
        <BrandLogo variant="lockup-auto" className="h-10 w-auto mx-auto mb-6 rounded-lg" />

        {/* Card */}
        <div className="card !p-5 sm:!p-7 flex flex-col items-center text-center gap-5">

          {/* Authenticating */}
          {state === 'authenticating' && (
            <div role="status" className="flex flex-col items-center gap-4">
              <div className="w-16 h-16 bg-[var(--surface-subtle)] border border-[var(--border)] rounded-xl flex items-center justify-center">
                <Loader2 className="w-8 h-8 text-[var(--accent-1)] animate-spin" aria-hidden="true" />
              </div>
              <div>
                <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">{t('common.loading')}</h1>
              </div>
            </div>
          )}

          {/* Needs explicit Face ID confirmation (qr_and_face_id) */}
          {state === 'needs-face-id' && (
            <>
              <div className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-[var(--accent-soft)] rounded-xl flex items-center justify-center">
                  <Fingerprint className="w-8 h-8 text-[var(--accent-1)]" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">
                    {t('attendance.checkin.qrFaceIdStepTitle')}
                  </h1>
                  <p className="text-sm text-[var(--muted-foreground)]">
                    {t('attendance.checkin.qrFaceIdStepBody')}
                  </p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                <button
                  type="button"
                  disabled={submittingAction}
                  onClick={() => void handleFaceIdConfirm()}
                  className="btn-primary w-full min-h-11 justify-center rounded-lg"
                >
                  <Fingerprint className="w-4 h-4" aria-hidden="true" />
                  {t('attendance.checkin.confirmFaceIdButton')}
                </button>
                <button
                  type="button"
                  onClick={() => navigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          {/* Needs live camera photo */}
          {(state === 'needs-photo' || state === 'photo-required') && (
            <>
              <div className="flex flex-col items-center gap-4">
                <div className="w-16 h-16 bg-[var(--accent-soft)] rounded-xl flex items-center justify-center">
                  <Camera className="w-8 h-8 text-[var(--accent-1)]" aria-hidden="true" />
                </div>
                <div>
                  <h1 className="text-xl font-bold text-[var(--foreground)] mb-1">
                    {t('attendance.photo.checkInTitle')}
                  </h1>
                  <p className="text-sm text-[var(--muted-foreground)] break-words">
                    {error ? translateServerMessage(error) : t('attendance.photo.requiredDescription')}
                  </p>
                </div>
              </div>
              <div className="w-full space-y-2.5">
                <button
                  type="button"
                  onClick={() => setPhotoModalOpen(true)}
                  className="btn-primary w-full min-h-11 justify-center rounded-lg"
                >
                  <Camera className="w-4 h-4" aria-hidden="true" />
                  {t('attendance.photo.openCamera')}
                </button>
                <button
                  type="button"
                  onClick={() => navigate(attendanceHref)}
                  className="btn-secondary w-full min-h-11 justify-center rounded-lg"
                >
                  {t('attendance.scan.goToPortal')}
                </button>
              </div>
            </>
          )}

          <AttendanceScanStatusCard
            state={state}
            error={error}
            record={record}
            userFullName={user?.full_name}
            enrollingDevice={enrollingDevice}
            enrollPending={enrollPending}
            portalOnly={portalOnly}
            attendanceHref={attendanceHref}
            fallbackHref={fallbackHref}
            retry={retry}
            onEnrollDevice={() => void handleEnrollThisDevice()}
            onNavigate={navigate}
          />
        </div>
      </div>

      <LivePhotoCaptureModal
        open={photoModalOpen}
        title={t('attendance.photo.checkInTitle')}
        description={
          methodMeta?.photo_mode === 'required'
            ? t('attendance.photo.requiredDescription')
            : t('attendance.photo.optionalDescription')
        }
        required={methodMeta?.photo_mode === 'required'}
        submitting={submittingAction}
        onConfirm={(photoBase64) => void submitScannedCheckIn(photoBase64, pendingCred)}
        onCancel={() => {
          setPhotoModalOpen(false);
          if (state === 'needs-photo') {
            navigate(attendanceHref);
          }
        }}
      />
    </main>
  );
}
