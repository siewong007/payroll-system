import { useCallback, useEffect, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import QRCode from 'qrcode';
import { AlertCircle, QrCode, RefreshCw } from 'lucide-react';
import { Modal } from '@/components/ui/Modal';
import { Skeleton } from '@/components/ui/Skeleton';
import {
  createPersonalQr, issueDeviceChallenge, type DeviceBindingMode, type PersonalQrResponse,
} from '@/api/attendance';
import { getEnrolledDeviceId, signDeviceChallenge } from '@/lib/deviceKey';
import { getErrorMessage } from '@/lib/utils';

interface PersonalKioskPassModalProps {
  open: boolean;
  onClose: () => void;
  hasOpenSession: boolean;
  deviceMode: DeviceBindingMode;
  scopeKey: string;
}

export function PersonalKioskPassModal({
  open,
  onClose,
  hasOpenSession,
  deviceMode,
  scopeKey,
}: PersonalKioskPassModalProps) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [pass, setPass] = useState<PersonalQrResponse | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string>('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [secondsLeft, setSecondsLeft] = useState(0);
  const inFlightRef = useRef(false);
  const expiresAtMonoRef = useRef(0);

  const action: 'check_in' | 'check_out' = hasOpenSession ? 'check_out' : 'check_in';

  const generatePass = useCallback(async () => {
    if (inFlightRef.current) return;
    inFlightRef.current = true;
    setLoading(true);
    setError(null);
    try {
      let deviceProof;
      if (deviceMode !== 'none') {
        const enrolledId = await getEnrolledDeviceId(scopeKey);
        if (enrolledId) {
          try {
            const challenge = await issueDeviceChallenge('personal_qr');
            const proof = await signDeviceChallenge(challenge, 'personal_qr', scopeKey);
            if (proof) deviceProof = proof;
          } catch {
            if (deviceMode === 'enforce') {
              throw new Error(t('attendance.device.signFailed'));
            }
          }
        }
      }
      const next = await createPersonalQr({
        action,
        ...(deviceProof ? { device_proof: deviceProof } : {}),
      });
      const dataUrl = await QRCode.toDataURL(next.qr_payload, {
        width: 260,
        margin: 2,
        color: { dark: '#0f172a', light: '#ffffff' },
      });
      const ttlSecs = next.ttl_seconds > 0 ? next.ttl_seconds : 60;
      expiresAtMonoRef.current = performance.now() + ttlSecs * 1000;
      setPass(next);
      setQrDataUrl(dataUrl);
      setSecondsLeft(ttlSecs);
    } catch (err) {
      expiresAtMonoRef.current = 0;
      setPass(null);
      setQrDataUrl('');
      setSecondsLeft(0);
      setError(getErrorMessage(err, t('attendance.kioskPass.failed')));
    } finally {
      inFlightRef.current = false;
      setLoading(false);
    }
  }, [action, deviceMode, scopeKey, t]);

  useEffect(() => {
    if (!open) {
      inFlightRef.current = false;
      expiresAtMonoRef.current = 0;
      setPass(null);
      setQrDataUrl('');
      setError(null);
      setSecondsLeft(0);
      return;
    }
    void generatePass();
  }, [open, generatePass]);

  useEffect(() => {
    if (!open || !pass) return;
    const updateRemaining = () => {
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
      const remain = Math.max(0, Math.ceil((expiresAtMonoRef.current - performance.now()) / 1000));
      setSecondsLeft(remain);
      if (remain <= 0) {
        void generatePass();
      }
    };
    const id = window.setInterval(updateRemaining, 1000);
    const onVisibility = () => {
      if (document.visibilityState === 'visible') {
        updateRemaining();
      }
    };
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.clearInterval(id);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [open, pass, generatePass]);

  const ttl = pass?.ttl_seconds || 60;
  const pct = Math.min(100, Math.max(0, (secondsLeft / ttl) * 100));

  const handleClose = () => {
    void queryClient.invalidateQueries({ queryKey: ['attendance-today'] });
    onClose();
  };

  return (
    <Modal
      open={open}
      onClose={handleClose}
      title={t('attendance.kioskPass.title')}
      maxWidth="max-w-sm"
      footer={
        <div className="grid grid-cols-2 gap-2 sm:flex sm:items-center sm:justify-end">
          <button type="button" onClick={() => void generatePass()} disabled={loading} className="btn-secondary flex items-center justify-center gap-1.5">
            <RefreshCw className={`w-4 h-4 ${loading ? 'animate-spin' : ''}`} />
            {t('common.refresh')}
          </button>
          <button type="button" onClick={handleClose} className="btn-primary justify-center">
            {t('common.close')}
          </button>
        </div>
      }
    >
      <div className="flex flex-col items-center text-center space-y-4">
        <span className="inline-flex items-center gap-1.5 rounded-full bg-[var(--accent-soft)] text-[var(--accent-1)] px-3 py-1 text-xs font-semibold">
          <QrCode className="w-3.5 h-3.5" />
          {action === 'check_out' ? t('attendance.kioskPass.checkOutBadge') : t('attendance.kioskPass.checkInBadge')}
        </span>

        {error ? (
          <div className="w-full rounded-lg bg-red-50 dark:bg-red-900/20 border border-red-200 dark:border-red-800 p-4 text-sm text-red-700 dark:text-red-300 flex items-start gap-2 text-left">
            <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
            <span className="break-words min-w-0">{error}</span>
          </div>
        ) : qrDataUrl ? (
          <div className="p-4 rounded-xl bg-white border border-[var(--border)] max-w-full">
            <img src={qrDataUrl} alt={t('attendance.kioskPass.title')} className="w-60 h-60 max-w-full aspect-square" />
          </div>
        ) : (
          <Skeleton className="w-60 h-60 max-w-full aspect-square rounded-xl" />
        )}

        {pass && !error && (
          <div className="w-full space-y-1.5">
            <div className="w-full h-1.5 rounded-full bg-[var(--surface-subtle)] overflow-hidden">
              <div
                className="h-full bg-[var(--accent-1)] origin-left transition-transform duration-1000"
                style={{ transform: `scaleX(${pct / 100})` }}
              />
            </div>
            <p className="text-xs text-[var(--muted-foreground)] tabular-nums">
              {t('attendance.kioskPass.expiresIn', { seconds: secondsLeft })}
            </p>
          </div>
        )}

        <p className="text-xs text-[var(--muted-foreground)]">
          {t('attendance.kioskPass.instruction')}
        </p>
      </div>
    </Modal>
  );
}
