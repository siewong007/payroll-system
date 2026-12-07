import { useState, useEffect, useRef, useCallback } from 'react';
import { useParams } from 'react-router';
import { useTranslation } from 'react-i18next';
import { RefreshCw, Wifi, Clock, ShieldAlert, QrCode, Camera, CheckCircle2, XCircle, Lock, Unlink } from 'lucide-react';
import QRCode from 'qrcode';
import { fetchKioskQr, submitKioskCheckIn, verifyKioskPin, type KioskCheckInResponse } from '@/api/kiosk';
import { consumePrimedPublicTheme, getPublicTheme } from '@/api/platform';
import { BrandLogo } from '@/components/ui/BrandLogo';
import { useAppearance } from '@/context/ThemeContext';
import { isFestiveThemeMode, type FestiveThemeMode } from '@/lib/festiveThemes';
import { useQrCameraScanner } from '@/hooks/useQrCameraScanner';
import { parsePersonalQrToken } from '@/lib/attendance';
import { formatTimeSeconds, formatDateLong } from '@/lib/format';
import { getErrorMessage } from '@/lib/utils';

type Status =
  | { kind: 'loading' }
  | { kind: 'ok'; scanUrl: string; ttl: number; startedAt: number }
  | { kind: 'transient'; message: string }
  | { kind: 'fatal'; message: string };

const FALLBACK_TTL = 60;
const MAX_BACKOFF_MS = 60_000;
const KIOSK_SECRET_STORAGE_KEY = 'kiosk_secret_v1';
const KIOSK_REMEMBER_STORAGE_KEY = 'kiosk_remember_v1';

/** Re-mint this many seconds before the server deadline, covering request latency. */
const GUARD_SECONDS = 5;

/**
 * The floor no clock, effect or future refactor can get under: two mints can
 * never happen within this window. Everything else here is a correctness fix;
 * this is the containment. A tablet whose clock ran fast used to read every
 * freshly minted token as already expired and mint again immediately, and
 * because the rate limiters key on the forwarded client IP, one such tablet
 * drained the bucket for every kiosk behind that address.
 */
const MIN_MINT_INTERVAL_MS = 5_000;

export function AttendanceKioskPublic() {
  const { t } = useTranslation();
  const { syncServerFestiveTheme } = useAppearance();
  const { kioskKey: paramKey = '' } = useParams<{ kioskKey: string }>();
  const [rememberDevice, setRememberDevice] = useState<boolean>(() => {
    try {
      return window.localStorage.getItem(KIOSK_REMEMBER_STORAGE_KEY) === '1';
    } catch {
      return false;
    }
  });
  const [kioskKey, setKioskKey] = useState<string>(() => {
    const fromHash = window.location.hash.replace(/^#/, '').trim();
    const remembered = (() => {
      try {
        return window.localStorage.getItem(KIOSK_REMEMBER_STORAGE_KEY) === '1';
      } catch {
        return false;
      }
    })();
    if (fromHash) {
      try {
        window.sessionStorage.setItem(KIOSK_SECRET_STORAGE_KEY, fromHash);
        if (remembered) window.localStorage.setItem(KIOSK_SECRET_STORAGE_KEY, fromHash);
      } catch {
        /* ignore quota / privacy mode failures */
      }
      return fromHash;
    }
    if (paramKey) {
      try {
        window.sessionStorage.setItem(KIOSK_SECRET_STORAGE_KEY, paramKey);
        if (remembered) window.localStorage.setItem(KIOSK_SECRET_STORAGE_KEY, paramKey);
      } catch {
        /* ignore quota / privacy mode failures */
      }
      return paramKey;
    }
    try {
      const fromSession = window.sessionStorage.getItem(KIOSK_SECRET_STORAGE_KEY);
      if (fromSession) return fromSession;
      if (remembered) {
        return window.localStorage.getItem(KIOSK_SECRET_STORAGE_KEY) ?? '';
      }
      return '';
    } catch {
      return '';
    }
  });
  const [kioskMeta, setKioskMeta] = useState<{
    companyName?: string;
    timezone?: string;
    pinLocked: boolean;
  }>({ pinLocked: false });
  const [pinModalAction, setPinModalAction] = useState<'qr' | 'camera' | 'unpair' | 'unremember' | null>(null);
  const [pinInput, setPinInput] = useState('');
  const [pinError, setPinError] = useState('');
  const [verifyingPin, setVerifyingPin] = useState(false);
  const [captureCountdown, setCaptureCountdown] = useState<number | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  // Immediately scrub any kiosk secret from the address bar / browser history
  // (both `#secret` fragments and legacy `/kiosk/:kioskKey` URLs).
  useEffect(() => {
    const legacyPath =
      window.location.pathname.startsWith('/kiosk/') &&
      window.location.pathname.length > '/kiosk/'.length;
    if (window.location.hash || legacyPath) {
      window.history.replaceState(null, '', '/kiosk');
    }
  }, []);
  const [status, setStatus] = useState<Status>({ kind: 'loading' });
  const [mode, setMode] = useState<'qr' | 'camera'>('qr');
  const [cameraError, setCameraError] = useState<string | null>(null);
  const [cameraBanner, setCameraBanner] = useState<
    | { kind: 'ok'; data: KioskCheckInResponse }
    | { kind: 'err'; message: string }
    | null
  >(null);
  const kioskVideoRef = useRef<HTMLVideoElement | null>(null);
  const submittingCameraRef = useRef(false);
  const [submittingCamera, setSubmittingCamera] = useState(false);
  const recentTokenRef = useRef<{ token: string; at: number } | null>(null);
  const bannerTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const countdownTimerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const cameraSessionRef = useRef(0);
  const [timeLeft, setTimeLeft] = useState(FALLBACK_TTL);
  const [retrying, setRetrying] = useState(false);
  const backoffRef = useRef(2000);
  const lastMintRef = useRef(Number.NEGATIVE_INFINITY);
  const mintTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const statusKindRef = useRef<Status['kind']>('loading');
  const modeRef = useRef(mode);
  const nextRefreshAtRef = useRef(0);
  const fetchTokenRef = useRef<() => Promise<void>>(() => Promise.resolve());
  const hasCompanyThemeRef = useRef(false);

  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);

  useEffect(() => {
    statusKindRef.current = status.kind;
    if (status.kind === 'ok') {
      nextRefreshAtRef.current = status.startedAt + Math.max(1, status.ttl - GUARD_SECONDS) * 1000;
    }
  }, [status]);

  // Block search engines, Referer leakage, and apply dark obsidian kiosk chrome cleanly via CSS token.
  useEffect(() => {
    const m1 = document.createElement('meta');
    m1.name = 'robots';
    m1.content = 'noindex, nofollow';
    document.head.appendChild(m1);
    const m2 = document.createElement('meta');
    m2.name = 'referrer';
    m2.content = 'no-referrer';
    document.head.appendChild(m2);
    const prevKioskDark = document.documentElement.getAttribute('data-kiosk-dark');
    document.documentElement.setAttribute('data-kiosk-dark', 'true');
    const themeColorMeta = document.querySelector('meta[name="theme-color"]');
    const prevThemeColor = themeColorMeta?.getAttribute('content') ?? null;
    themeColorMeta?.setAttribute('content', '#030712');
    return () => {
      document.head.removeChild(m1);
      document.head.removeChild(m2);
      if (prevKioskDark !== null) {
        document.documentElement.setAttribute('data-kiosk-dark', prevKioskDark);
      } else {
        document.documentElement.removeAttribute('data-kiosk-dark');
      }
      if (themeColorMeta) {
        if (prevThemeColor !== null) {
          themeColorMeta.setAttribute('content', prevThemeColor);
        } else {
          themeColorMeta.removeAttribute('content');
        }
      }
    };
  }, []);

  // Show the platform default theme immediately when kiosk is unpaired, loading, or disconnected.
  useEffect(() => {
    let cancelled = false;
    const loadPublicFallback = async () => {
      try {
        const publicTheme = await (consumePrimedPublicTheme() ?? getPublicTheme());
        if (cancelled || hasCompanyThemeRef.current) return;
        const effective: FestiveThemeMode = isFestiveThemeMode(publicTheme.effective_festive_theme)
          ? publicTheme.effective_festive_theme
          : isFestiveThemeMode(publicTheme.festive_theme)
            ? publicTheme.festive_theme
            : 'none';
        const effectiveMotion = Boolean(
          publicTheme.effective_festive_motion_enabled ?? publicTheme.festive_motion_enabled ?? true,
        );
        syncServerFestiveTheme(effective, effectiveMotion, effective, effectiveMotion);
      } catch {
        // Ignore offline/network failures while waiting for kiosk heartbeat.
      }
    };
    void loadPublicFallback();
    return () => {
      cancelled = true;
    };
  }, [syncServerFestiveTheme]);

  const mountedRef = useRef(true);
  // One timer for every scheduled mint, so a reschedule replaces the pending one
  // instead of stacking a second alongside it.
  const scheduleMint = useCallback((delayMs: number) => {
    if (!mountedRef.current) return;
    if (mintTimerRef.current !== null) {
      clearTimeout(mintTimerRef.current);
    }
    mintTimerRef.current = setTimeout(() => {
      mintTimerRef.current = null;
      if (mountedRef.current) {
        void fetchTokenRef.current();
      }
    }, Math.max(0, delayMs));
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (mintTimerRef.current !== null) {
        clearTimeout(mintTimerRef.current);
      }
    };
  }, []);

  const fetchToken = useCallback(async () => {
    if (!mountedRef.current || modeRef.current !== 'qr') return;
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
    // Defer rather than drop: the backoff retry after a network error asks for
    // 2 s, and silently swallowing it would strand the kiosk on its error card.
    const sinceLastMint = performance.now() - lastMintRef.current;
    if (sinceLastMint < MIN_MINT_INTERVAL_MS) {
      scheduleMint(MIN_MINT_INTERVAL_MS - sinceLastMint);
      return;
    }
    lastMintRef.current = performance.now();

    try {
      const data = await fetchKioskQr(kioskKey);
      if (!mountedRef.current) return;
      backoffRef.current = 2000;
      setRetrying(false);
      setKioskMeta({
        companyName: data.company_name,
        timezone: data.timezone,
        pinLocked: Boolean(data.pin_locked),
      });
      if (isFestiveThemeMode(data.festive_theme)) {
        hasCompanyThemeRef.current = true;
        const motion = Boolean(data.festive_motion_enabled ?? true);
        syncServerFestiveTheme(data.festive_theme, motion, data.festive_theme, motion);
      }
      const ttl = data.ttl_seconds > 0 ? data.ttl_seconds : FALLBACK_TTL;
      setStatus({
        kind: 'ok',
        scanUrl: data.scan_url,
        ttl,
        startedAt: performance.now(),
      });
      scheduleMint(Math.max(MIN_MINT_INTERVAL_MS, (ttl - GUARD_SECONDS) * 1000));
    } catch (err: unknown) {
      if (!mountedRef.current) return;
      setRetrying(false);
      const e = err as { response?: { status?: number } };
      const code = e.response?.status;
      if (code === 401) {
        try {
          window.sessionStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
          window.localStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
        } catch {
          /* ignore */
        }
        setStatus({
          kind: 'fatal',
          message: t('attendance.kiosk.disconnected'),
        });
        return;
      }
      const wait = Math.min(MAX_BACKOFF_MS, backoffRef.current);
      backoffRef.current = Math.min(MAX_BACKOFF_MS, backoffRef.current * 2);
      const note =
        code === 429
          ? t('attendance.kiosk.rateLimited', { secs: Math.round(wait / 1000) })
          : t('attendance.kiosk.networkProblem', { secs: Math.round(wait / 1000) });
      setStatus({ kind: 'transient', message: note });
      scheduleMint(wait);
    }
  }, [kioskKey, scheduleMint, syncServerFestiveTheme, t]); // eslint-disable-line react-hooks/exhaustive-deps -- Babel cannot identify setStatus as a stable React setter.

  useEffect(() => {
    fetchTokenRef.current = fetchToken;
  }, [fetchToken]);

  useEffect(() => {
    if (!kioskKey || mode !== 'qr') return;
    // Defer one microtask so the lint rule (and React Compiler) sees this as not
    // a synchronous render→setState chain.
    scheduleMint(0);
    return () => {
      if (mintTimerRef.current !== null) {
        clearTimeout(mintTimerRef.current);
        mintTimerRef.current = null;
      }
    };
  }, [kioskKey, mode, scheduleMint]);

  const cameraEnabled = Boolean(kioskKey) && mode === 'camera' && status.kind !== 'fatal';

  useEffect(() => {
    if (!cameraEnabled) {
      cameraSessionRef.current += 1;
      submittingCameraRef.current = false;
      setSubmittingCamera(false);
      setCaptureCountdown(null);
      if (countdownTimerRef.current !== null) {
        clearInterval(countdownTimerRef.current);
        countdownTimerRef.current = null;
      }
      if (bannerTimerRef.current !== null) {
        clearTimeout(bannerTimerRef.current);
        bannerTimerRef.current = null;
      }
      return;
    }

    cameraSessionRef.current += 1;
    setCameraError(null);

    return () => {
      cameraSessionRef.current += 1;
      submittingCameraRef.current = false;
      setSubmittingCamera(false);
      setCaptureCountdown(null);
      if (countdownTimerRef.current !== null) {
        clearInterval(countdownTimerRef.current);
        countdownTimerRef.current = null;
      }
      if (bannerTimerRef.current !== null) {
        clearTimeout(bannerTimerRef.current);
        bannerTimerRef.current = null;
      }
    };
  }, [cameraEnabled]);

  const handleKioskDecoded = useCallback(
    (decodedText: string) => {
      const session = cameraSessionRef.current;
      if (!kioskKey || submittingCameraRef.current) return;
      const personalToken = parsePersonalQrToken(decodedText);
      if (!personalToken) return;
      const nowMs = performance.now();
      if (
        recentTokenRef.current &&
        recentTokenRef.current.token === personalToken &&
        nowMs - recentTokenRef.current.at < 4500
      ) {
        return;
      }

      const showBanner = (
        next: { kind: 'ok'; data: KioskCheckInResponse } | { kind: 'err'; message: string },
      ) => {
        if (cameraSessionRef.current !== session) return;
        setCameraBanner(next);
        if (bannerTimerRef.current !== null) clearTimeout(bannerTimerRef.current);
        bannerTimerRef.current = setTimeout(() => {
          if (cameraSessionRef.current === session) setCameraBanner(null);
        }, 4000);
      };

      const captureFrame = (): string | undefined => {
        const video = kioskVideoRef.current;
        if (!video || !video.videoWidth || !video.videoHeight) return undefined;
        const scale = Math.min(1, 640 / video.videoWidth);
        const canvas = document.createElement('canvas');
        canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
        canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
        const ctx = canvas.getContext('2d');
        if (!ctx) return undefined;
        ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
        let dataUrl = canvas.toDataURL('image/jpeg', 0.8);
        if (dataUrl.length > 500 * 1024) {
          dataUrl = canvas.toDataURL('image/jpeg', 0.6);
        }
        return dataUrl;
      };

      const finishSubmit = (token: string) => {
        if (cameraSessionRef.current !== session) {
          return;
        }
        const photoBase64 = captureFrame();
        void submitKioskCheckIn(kioskKey, {
          personal_token: token,
          ...(photoBase64 ? { photo_base64: photoBase64 } : {}),
        })
          .then((res) => {
            if (cameraSessionRef.current === session) showBanner({ kind: 'ok', data: res });
          })
          .catch((err: unknown) => {
            if (cameraSessionRef.current !== session) return;
            const code = (err as { response?: { status?: number } }).response?.status;
            if (code === 401) {
              try {
                window.sessionStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
                window.localStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
              } catch {
                /* ignore */
              }
              setStatus({ kind: 'fatal', message: t('attendance.kiosk.disconnected') });
              setMode('qr');
              return;
            }
            showBanner({
              kind: 'err',
              message: getErrorMessage(err, t('attendance.kiosk.cameraCheckInFailed')),
            });
          })
          .finally(() => {
            if (cameraSessionRef.current !== session) return;
            submittingCameraRef.current = false;
            setSubmittingCamera(false);
            setCaptureCountdown(null);
          });
      };

      submittingCameraRef.current = true;
      setSubmittingCamera(true);
      recentTokenRef.current = { token: personalToken, at: nowMs };
      let remaining = 2;
      setCaptureCountdown(remaining);
      countdownTimerRef.current = setInterval(() => {
        if (cameraSessionRef.current !== session) {
          if (countdownTimerRef.current) {
            clearInterval(countdownTimerRef.current);
            countdownTimerRef.current = null;
          }
          return;
        }
        remaining -= 1;
        if (remaining > 0) {
          setCaptureCountdown(remaining);
        } else {
          if (countdownTimerRef.current) {
            clearInterval(countdownTimerRef.current);
            countdownTimerRef.current = null;
          }
          setCaptureCountdown(null);
          finishSubmit(personalToken);
        }
      }, 1000);
    },
    [kioskKey, t], // eslint-disable-line react-hooks/exhaustive-deps -- Babel cannot identify setStatus as a stable React setter.
  );

  const handleKioskCameraError = useCallback(
    (err: unknown) => {
      setCameraError(getErrorMessage(err, t('attendance.qr.cameraFailed')));
    },
    [t],
  );

  const { retry: retryKioskCamera } = useQrCameraScanner({
    enabled: cameraEnabled,
    paused: captureCountdown !== null || submittingCamera,
    facingMode: 'user',
    fps: 4,
    videoRef: kioskVideoRef,
    onDecoded: handleKioskDecoded,
    onError: handleKioskCameraError,
  });

  // Keep tablet screen awake and recover promptly on reconnect / wake-from-sleep.
  useEffect(() => {
    if (!kioskKey) return;
    let wakeLock: { release: () => Promise<void> } | null = null;
    let disposed = false;

    const acquireWakeLock = async () => {
      if (disposed || typeof navigator === 'undefined') return;
      const wl = (navigator as Navigator & { wakeLock?: { request: (type: 'screen') => Promise<{ release: () => Promise<void> }> } }).wakeLock;
      if (!wl || document.visibilityState !== 'visible') return;
      try {
        const sentinel = await wl.request('screen');
        if (disposed) {
          void sentinel.release().catch(() => {});
          return;
        }
        wakeLock = sentinel;
      } catch {
        /* browser or power-saver refused Wake Lock — non-fatal */
      }
    };

    const handleVisibility = () => {
      if (document.visibilityState !== 'visible') return;
      void acquireWakeLock();
      if (modeRef.current !== 'qr') return;
      const kind = statusKindRef.current;
      if (kind === 'transient' || (kind === 'ok' && performance.now() >= nextRefreshAtRef.current)) {
        backoffRef.current = 2000;
        scheduleMint(0);
      }
    };

    const handleOnline = () => {
      if (modeRef.current === 'qr' && statusKindRef.current === 'transient') {
        backoffRef.current = 2000;
        scheduleMint(0);
      }
    };

    void acquireWakeLock();
    document.addEventListener('visibilitychange', handleVisibility);
    window.addEventListener('online', handleOnline);

    return () => {
      disposed = true;
      document.removeEventListener('visibilitychange', handleVisibility);
      window.removeEventListener('online', handleOnline);
      if (wakeLock) {
        void wakeLock.release().catch(() => { /* ignore */ });
      }
    };
  }, [kioskKey, scheduleMint]);

  // Draw QR whenever scanUrl changes, clearing qrcode's fixed inline px dimensions
  // so responsive CSS scales the canvas cleanly inside narrow mobile viewports.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (status.kind !== 'ok' || !canvas) return;
    let cancelled = false;
    const clearInlineSize = () => {
      canvas.style.removeProperty('width');
      canvas.style.removeProperty('height');
    };
    void Promise.resolve(
      QRCode.toCanvas(canvas, status.scanUrl, {
        width: 400,
        margin: 2,
        errorCorrectionLevel: 'M',
        color: { dark: '#111827', light: '#ffffff' },
      }),
    )
      .then(() => {
        if (!cancelled) clearInlineSize();
      })
      .catch(() => {});
    clearInlineSize();
    return () => {
      cancelled = true;
    };
  }, [status]);

  // Countdown. Both terms come from the same monotonic local clock, so a device
  // whose wall clock is minutes off the server still shows a full TTL.
  useEffect(() => {
    if (status.kind !== 'ok' || mode !== 'qr') return;
    const { ttl, startedAt } = status;
    const tick = () => {
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
      setTimeLeft(Math.max(0, Math.ceil(ttl - (performance.now() - startedAt) / 1000)));
    };
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, [status, mode]);

  const performUnpair = useCallback(() => {
    try {
      window.sessionStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
      window.localStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
      window.localStorage.removeItem(KIOSK_REMEMBER_STORAGE_KEY);
    } catch {
      /* ignore */
    }
    setRememberDevice(false);
    setKioskKey('');
    setStatus({ kind: 'fatal', message: t('attendance.kiosk.missingCredential') });
  }, [t]);

  const requestProtectedAction = (action: 'qr' | 'camera' | 'unpair' | 'unremember') => {
    if (action !== 'unpair' && action !== 'unremember' && mode === action) return;
    if (kioskMeta.pinLocked) {
      setPinInput('');
      setPinError('');
      setPinModalAction(action);
      return;
    }
    if (action === 'unpair') performUnpair();
    else if (action === 'unremember') toggleRememberDevice(false);
    else setMode(action);
  };

  const handlePinVerify = async () => {
    if (!pinModalAction || !pinInput.trim()) return;
    setVerifyingPin(true);
    setPinError('');
    try {
      const res = await verifyKioskPin(kioskKey, pinInput.trim());
      if (!res.valid) {
        setPinError(t('attendance.kiosk.pinInvalid'));
        return;
      }
      const pending = pinModalAction;
      setPinModalAction(null);
      setPinInput('');
      if (pending === 'unpair') performUnpair();
      else if (pending === 'unremember') toggleRememberDevice(false);
      else setMode(pending);
    } catch (err) {
      setPinError(getErrorMessage(err, t('attendance.kiosk.pinInvalid')));
    } finally {
      setVerifyingPin(false);
    }
  };

  const toggleRememberDevice = (checked: boolean) => {
    setRememberDevice(checked);
    try {
      if (checked && kioskKey) {
        window.localStorage.setItem(KIOSK_REMEMBER_STORAGE_KEY, '1');
        window.localStorage.setItem(KIOSK_SECRET_STORAGE_KEY, kioskKey);
      } else {
        window.localStorage.removeItem(KIOSK_REMEMBER_STORAGE_KEY);
        window.localStorage.removeItem(KIOSK_SECRET_STORAGE_KEY);
      }
    } catch {
      /* ignore */
    }
  };

  const effectiveStatus: Status = !kioskKey
    ? { kind: 'fatal', message: t('attendance.kiosk.missingCredential') }
    : status;
  const ttl = effectiveStatus.kind === 'ok' ? effectiveStatus.ttl : FALLBACK_TTL;
  const pctLeft = ttl > 0 ? Math.max(0, (timeLeft / ttl) * 100) : 0;
  const isLow = timeLeft <= 10;

  return (
    <main className="dark festive-shell relative z-[1] min-h-[100dvh] bg-[#09090B] text-white flex flex-col items-center justify-center px-4 sm:px-6 pt-[calc(1rem+env(safe-area-inset-top))] pb-[calc(1rem+env(safe-area-inset-bottom))] sm:pt-[calc(1.5rem+env(safe-area-inset-top))] sm:pb-[calc(1.5rem+env(safe-area-inset-bottom))] select-none overflow-x-clip">
      <div className="festive-kiosk-card w-full max-w-md sm:max-w-lg md:max-w-xl lg:max-w-4xl bg-[#111113] border border-zinc-800 rounded-xl p-4 sm:p-8 grid grid-cols-1 lg:grid-cols-2 lg:items-center gap-6 lg:gap-10">
        {/* Info / Clock column (left on landscape, split cleanly below QR on portrait) */}
        <div className="min-w-0 flex flex-col items-center lg:items-start text-center lg:text-left gap-6">
          <div>
            <BrandLogo variant="lockup-dark" priority className="h-10 w-auto mx-auto lg:mx-0 mb-2 rounded-lg" />
            {kioskMeta.companyName && (
              <p className="text-sm font-semibold text-white mb-0.5">{kioskMeta.companyName}</p>
            )}
            <h1 className="text-zinc-400 text-xs font-medium uppercase tracking-wider">
              {t('attendance.kiosk.title')}
            </h1>
          </div>

          <KioskWallClock alignedLeftOnLarge timeZone={kioskMeta.timezone} />

          {kioskKey && effectiveStatus.kind !== 'fatal' && (
            <div className="space-y-2.5 w-full max-w-xs">
              <div className="grid grid-cols-2 w-full rounded-lg bg-zinc-900 border border-zinc-800 p-1 gap-1">
                <button
                  type="button"
                  onClick={() => requestProtectedAction('qr')}
                  className={`inline-flex min-h-11 items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-semibold transition-colors ${
                    mode === 'qr'
                      ? 'bg-emerald-500 text-zinc-950'
                      : 'text-zinc-300 hover:text-white'
                  }`}
                >
                  <QrCode className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                  <span className="truncate">{t('attendance.kiosk.modeDisplayQr')}</span>
                </button>
                <button
                  type="button"
                  onClick={() => requestProtectedAction('camera')}
                  className={`inline-flex min-h-11 items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-semibold transition-colors ${
                    mode === 'camera'
                      ? 'bg-emerald-500 text-zinc-950'
                      : 'text-zinc-300 hover:text-white'
                  }`}
                >
                  <Camera className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                  <span className="truncate">{t('attendance.kiosk.modeCameraCheckIn')}</span>
                </button>
              </div>
              <div className="flex items-center justify-between gap-2 text-xs text-zinc-400">
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={rememberDevice}
                    onChange={(e) => {
                      if (e.target.checked) toggleRememberDevice(true);
                      else requestProtectedAction('unremember');
                    }}
                    className="rounded border-zinc-600 bg-zinc-900 accent-emerald-500"
                  />
                  <span>{t('attendance.kiosk.rememberDevice')}</span>
                </label>
                <button
                  type="button"
                  onClick={() => requestProtectedAction('unpair')}
                  className="inline-flex items-center gap-1 text-zinc-400 hover:text-red-300 transition-colors"
                >
                  <Unlink className="w-3 h-3" aria-hidden="true" />
                  <span>{t('attendance.kiosk.unpairDevice')}</span>
                </button>
              </div>
            </div>
          )}

          <ol className="hidden lg:block w-full bg-zinc-900/70 border border-zinc-800 rounded-xl p-4 space-y-2 text-left">
            {[1, 2, 3, 4].map((step) => (
              <li key={step} className="text-gray-200 text-sm flex items-start gap-2">
                <span className="text-emerald-400 shrink-0" aria-hidden="true">›</span>
                <span>
                  {mode === 'camera'
                    ? t(`attendance.kiosk.cameraSteps.${step}`)
                    : t(`attendance.kiosk.steps.${step}`)}
                </span>
              </li>
            ))}
          </ol>
        </div>

        {/* Right column: Display QR OR Camera Scanner */}
        {mode === 'camera' && kioskKey && effectiveStatus.kind !== 'fatal' ? (
          <div className="min-w-0 flex flex-col items-center gap-4 w-full">
            <div className="relative w-full max-w-[360px] aspect-square overflow-hidden rounded-xl bg-[#09090B] border border-zinc-800 flex items-center justify-center">
              <video
                ref={kioskVideoRef}
                playsInline
                muted
                autoPlay
                className="w-full h-full object-cover"
              />
              {cameraError && (
                <div className="absolute inset-0 bg-[#09090B]/95 p-6 text-center text-sm text-amber-200 flex flex-col items-center justify-center gap-3">
                  <ShieldAlert className="w-8 h-8 text-amber-400 mx-auto" />
                  <p>{cameraError}</p>
                  <button
                    type="button"
                    onClick={() => {
                      setCameraError(null);
                      retryKioskCamera();
                    }}
                    className="inline-flex items-center gap-2 px-4 py-2 min-h-11 rounded-xl bg-zinc-800 text-white text-xs font-semibold hover:bg-zinc-700"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                    {t('attendance.qr.tryCameraAgain')}
                  </button>
                </div>
              )}

              {captureCountdown !== null && (
                <div
                  role="status"
                  className="absolute inset-x-3 top-3 rounded-xl bg-zinc-950/90 border border-emerald-400/50 px-4 py-3 text-center text-white shadow-lg"
                >
                  <p className="text-sm font-semibold">
                    {t('attendance.kiosk.lookAtCamera', { seconds: captureCountdown })}
                  </p>
                </div>
              )}

              {cameraBanner && (
                <div
                  role="status"
                  className={`absolute inset-x-3 bottom-3 max-h-36 overflow-y-auto rounded-xl p-4 shadow-md border ${
                    cameraBanner.kind === 'ok'
                      ? 'bg-emerald-900/95 border-emerald-400/50 text-white'
                      : 'bg-red-950/95 border-red-400/50 text-red-100'
                  }`}
                >
                  {cameraBanner.kind === 'ok' ? (
                    <div className="flex items-start gap-3">
                      <CheckCircle2 className="w-6 h-6 text-emerald-300 shrink-0 mt-0.5" />
                      <div className="min-w-0">
                        <p className="font-bold text-base truncate">{cameraBanner.data.employee_name}</p>
                        <p className="text-xs text-emerald-100">
                          {cameraBanner.data.employee_number} ·{' '}
                          {cameraBanner.data.action === 'check_out'
                            ? t('attendance.kiosk.checkedOutOk')
                            : t('attendance.kiosk.checkedInOk')}
                          {' · '}
                          {formatTimeSeconds(cameraBanner.data.timestamp)}
                        </p>
                      </div>
                    </div>
                  ) : (
                    <div className="flex items-start gap-2.5 text-sm">
                      <XCircle className="w-5 h-5 text-red-300 shrink-0 mt-0.5" />
                      <span>{cameraBanner.message}</span>
                    </div>
                  )}
                </div>
              )}
            </div>
            <p className="text-xs text-zinc-400 text-center">
              {t('attendance.kiosk.cameraHint')}
            </p>
            <ol className="lg:hidden w-full bg-zinc-900/70 border border-zinc-800 rounded-xl p-4 space-y-2 text-left">
              {[1, 2, 3, 4].map((step) => (
                <li key={step} className="text-zinc-200 text-sm flex items-start gap-2">
                  <span className="text-emerald-400 shrink-0" aria-hidden="true">›</span>
                  <span>{t(`attendance.kiosk.cameraSteps.${step}`)}</span>
                </li>
              ))}
            </ol>
          </div>
        ) : (
        <div className="min-w-0 flex flex-col items-center gap-5 w-full">
          <div className="relative w-full flex justify-center">
            {effectiveStatus.kind === 'loading' && (
              <div
                role="status"
                aria-label={t('common.loading')}
                className="w-full max-w-[320px] md:max-w-[360px] aspect-square flex flex-col items-center justify-center gap-3 bg-zinc-900 border border-zinc-800 rounded-xl"
              >
                <div className="animate-spin rounded-full h-12 w-12 border-b-2 border-white" />
                <span className="sr-only">{t('common.loading')}</span>
              </div>
            )}
            {effectiveStatus.kind === 'transient' && (
              <div
                role="alert"
                className="w-full max-w-[320px] md:max-w-[360px] aspect-square flex flex-col items-center justify-center bg-amber-950/40 border border-amber-500/30 rounded-xl gap-3 px-6 text-center"
              >
                <Wifi className="w-10 h-10 text-amber-400" aria-hidden="true" />
                <p className="text-amber-200 text-sm">{effectiveStatus.message}</p>
                <button
                  type="button"
                  disabled={retrying}
                  onClick={() => {
                    setRetrying(true);
                    backoffRef.current = 2000;
                    scheduleMint(0);
                  }}
                  className="mt-1 min-h-11 inline-flex items-center gap-2 rounded-lg bg-amber-500/20 hover:bg-amber-500/30 border border-amber-400/40 px-4 py-2.5 text-sm font-semibold text-amber-100 transition-colors disabled:opacity-60"
                >
                  <RefreshCw className={`w-4 h-4 ${retrying ? 'animate-spin' : ''}`} aria-hidden="true" />
                  {t('attendance.kiosk.retryNow')}
                </button>
              </div>
            )}
            {effectiveStatus.kind === 'fatal' && (
              <div
                role="alert"
                className="w-full max-w-[320px] md:max-w-[360px] aspect-square flex flex-col items-center justify-center bg-red-950/50 border border-red-500/30 rounded-xl gap-3 px-6 text-center"
              >
                <ShieldAlert className="w-10 h-10 text-red-400" aria-hidden="true" />
                <p className="text-red-200 text-sm">{effectiveStatus.message}</p>
              </div>
            )}
            {effectiveStatus.kind === 'ok' && (
              <div className="relative w-full max-w-[320px] md:max-w-[360px] lg:max-w-[380px] bg-white border border-zinc-700 p-3 sm:p-4 rounded-xl">
                <canvas
                  ref={canvasRef}
                  role="img"
                  aria-label={t('attendance.kiosk.title')}
                  className={`block !w-full !h-auto max-w-full aspect-square rounded-lg transition-opacity ${
                    timeLeft === 0 ? 'opacity-30' : 'opacity-100'
                  }`}
                />
                {timeLeft === 0 && (
                  <div className="absolute inset-0 flex items-center justify-center">
                    <div
                      role="status"
                      className="rounded-lg bg-zinc-900 border border-zinc-700 px-4 py-2 text-sm font-semibold text-white shadow-md"
                    >
                      {t('attendance.qrPanel.refreshing')}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {effectiveStatus.kind === 'ok' && (
            <div className="w-full max-w-[320px] md:max-w-[360px] lg:max-w-[380px]">
              <div className="flex items-center justify-between text-xs mb-2">
                <div className="flex items-center gap-1.5 text-gray-300">
                  <RefreshCw className="w-3 h-3" aria-hidden="true" />
                  {t('attendance.kiosk.refreshesIn')}
                </div>
                <span
                  className={`font-bold tabular-nums text-base ${isLow ? 'text-red-400 motion-safe:animate-pulse' : 'text-white'}`}
                >
                  {t('attendance.kiosk.secondsShort', { count: timeLeft })}
                </span>
              </div>
              <div
                role="progressbar"
                aria-label={t('attendance.kiosk.refreshesIn')}
                aria-valuemin={0}
                aria-valuemax={ttl}
                aria-valuenow={timeLeft}
                className="h-2 bg-gray-800 rounded-full overflow-hidden"
              >
                <div
                  className={`h-full rounded-full origin-left transition-transform duration-1000 ${isLow ? 'bg-red-500' : 'bg-emerald-500'}`}
                  style={{ transform: `scaleX(${Math.max(0, Math.min(100, pctLeft)) / 100})` }}
                />
              </div>
            </div>
          )}

          {/* Instructions sit below QR on portrait tablets/phones so the QR code stays prominent */}
          <ol className="lg:hidden w-full bg-zinc-900/70 border border-zinc-800 rounded-xl p-4 space-y-2 text-left">
            {[1, 2, 3, 4].map((step) => (
              <li key={step} className="text-gray-200 text-sm flex items-start gap-2">
                <span className="text-emerald-400 shrink-0" aria-hidden="true">›</span>
                <span>{t(`attendance.kiosk.steps.${step}`)}</span>
              </li>
            ))}
          </ol>
        </div>
        )}
      </div>

      <div className="mt-6 flex items-center justify-center text-center gap-2 text-zinc-400 text-xs px-2">
        <Clock className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
        <span>
          {mode === 'camera' ? t('attendance.kiosk.cameraFooter') : t('attendance.kiosk.autoRegen')}
        </span>
      </div>

      {pinModalAction && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={t('attendance.kiosk.pinUnlockTitle')}
          className="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-4"
        >
          <div className="w-full max-w-xs rounded-xl bg-zinc-900 border border-zinc-700 p-5 space-y-4">
            <div className="flex items-center gap-2 text-white">
              <Lock className="w-4 h-4 text-emerald-400 shrink-0" aria-hidden="true" />
              <h2 className="text-sm font-semibold">{t('attendance.kiosk.pinUnlockTitle')}</h2>
            </div>
            <input
              type="password"
              inputMode="numeric"
              autoFocus
              maxLength={8}
              value={pinInput}
              onChange={(e) => setPinInput(e.target.value.replace(/\D/g, '').slice(0, 8))}
              placeholder={t('attendance.kiosk.pinPlaceholder')}
              aria-label={t('attendance.kiosk.pinPlaceholder')}
              className="w-full rounded-lg bg-zinc-950 border border-zinc-700 px-3 py-2 text-white text-center text-lg tracking-widest tabular-nums focus:outline-none focus:ring-2 focus:ring-emerald-500"
            />
            {pinError && (
              <p role="alert" className="text-xs text-red-400">{pinError}</p>
            )}
            <div className="flex gap-2">
              <button
                type="button"
                disabled={verifyingPin}
                onClick={() => {
                  setPinModalAction(null);
                  setPinInput('');
                  setPinError('');
                }}
                className="flex-1 min-h-10 rounded-lg border border-zinc-700 text-xs font-medium text-zinc-200 hover:bg-zinc-800"
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                disabled={verifyingPin || !pinInput.trim()}
                onClick={() => void handlePinVerify()}
                className="flex-1 min-h-10 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-zinc-950 text-xs font-semibold disabled:opacity-50"
              >
                {verifyingPin ? t('common.loading') : t('attendance.kiosk.pinUnlockConfirm')}
              </button>
            </div>
          </div>
        </div>
      )}
    </main>
  );
}

const kioskTimeFormatters = new Map<string, Intl.DateTimeFormat>();
const kioskDateFormatters = new Map<string, Intl.DateTimeFormat>();

function getKioskTimeFormatter(timeZone: string): Intl.DateTimeFormat {
  let fmt = kioskTimeFormatters.get(timeZone);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(undefined, {
      timeZone,
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
      hour12: true,
    });
    kioskTimeFormatters.set(timeZone, fmt);
  }
  return fmt;
}

function getKioskDateFormatter(timeZone: string): Intl.DateTimeFormat {
  let fmt = kioskDateFormatters.get(timeZone);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(undefined, {
      timeZone,
      weekday: 'long',
      day: 'numeric',
      month: 'long',
      year: 'numeric',
    });
    kioskDateFormatters.set(timeZone, fmt);
  }
  return fmt;
}

function KioskWallClock({
  alignedLeftOnLarge = false,
  timeZone,
}: {
  alignedLeftOnLarge?: boolean;
  timeZone?: string;
}) {
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(id);
  }, []);

  const timeStr = (() => {
    if (!timeZone) return formatTimeSeconds(now);
    try {
      return getKioskTimeFormatter(timeZone).format(now);
    } catch {
      return formatTimeSeconds(now);
    }
  })();

  const dateStr = (() => {
    if (!timeZone) return formatDateLong(now);
    try {
      return getKioskDateFormatter(timeZone).format(now);
    } catch {
      return formatDateLong(now);
    }
  })();

  return (
    <div className={alignedLeftOnLarge ? 'text-center lg:text-left' : 'text-center'}>
      <div className="text-3xl sm:text-5xl font-black text-white tabular-nums tracking-tight">
        {timeStr}
      </div>
      <div className="text-zinc-300 text-sm mt-1">{dateStr}</div>
    </div>
  );
}
