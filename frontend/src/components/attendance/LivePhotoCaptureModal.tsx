import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Camera, RotateCcw, TriangleAlert } from 'lucide-react';
import { Modal } from '@/components/ui/Modal';

const MAX_DATA_URL_BYTES = 500 * 1024;
const TARGET_MAX_WIDTH = 640;

interface LivePhotoCaptureModalProps {
  open: boolean;
  title: string;
  description?: string;
  required: boolean;
  submitting?: boolean;
  onConfirm: (photoBase64: string | null) => void;
  onCancel: () => void;
}

/**
 * Live-only camera capture for attendance check-in/out.
 * Uses navigator.mediaDevices.getUserMedia strictly (no file upload picker).
 */
export function LivePhotoCaptureModal({
  open,
  title,
  description,
  required,
  submitting = false,
  onConfirm,
  onCancel,
}: LivePhotoCaptureModalProps) {
  const { t } = useTranslation();
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const openRef = useRef(open);
  const cameraReqIdRef = useRef(0);

  const [cameraError, setCameraError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [captured, setCaptured] = useState<string | null>(null);

  useEffect(() => {
    openRef.current = open;
  }, [open]);

  const stopStream = useCallback(() => {
    cameraReqIdRef.current += 1;
    if (streamRef.current) {
      streamRef.current.getTracks().forEach((track) => track.stop());
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
  }, []);

  const startCamera = useCallback(async () => {
    stopStream();
    setCameraError(null);
    setCaptured(null);
    if (!navigator.mediaDevices?.getUserMedia) {
      setCameraError(t('attendance.photo.cameraUnavailable'));
      return;
    }
    const reqId = ++cameraReqIdRef.current;
    setStarting(true);
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: 'user', width: { ideal: 720 }, height: { ideal: 720 } },
        audio: false,
      });
      if (cameraReqIdRef.current !== reqId || !openRef.current) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      streamRef.current = stream;
      if (videoRef.current) {
        videoRef.current.srcObject = stream;
        await videoRef.current.play().catch(() => undefined);
      }
    } catch {
      if (cameraReqIdRef.current === reqId && openRef.current) {
        setCameraError(t('attendance.photo.cameraDenied'));
      }
    } finally {
      if (cameraReqIdRef.current === reqId) {
        setStarting(false);
      }
    }
  }, [stopStream, t]);

  useEffect(() => {
    if (!open) {
      stopStream();
      setCaptured(null);
      setCameraError(null);
      return;
    }
    void startCamera();
    return () => stopStream();
  }, [open, startCamera, stopStream]);

  const handleCapture = () => {
    const video = videoRef.current;
    if (!video || !video.videoWidth || !video.videoHeight) return;
    const scale = Math.min(1, TARGET_MAX_WIDTH / video.videoWidth);
    const width = Math.max(1, Math.round(video.videoWidth * scale));
    const height = Math.max(1, Math.round(video.videoHeight * scale));
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.translate(width, 0);
    ctx.scale(-1, 1);
    ctx.drawImage(video, 0, 0, width, height);

    let dataUrl = canvas.toDataURL('image/jpeg', 0.8);
    if (dataUrl.length > MAX_DATA_URL_BYTES) {
      dataUrl = canvas.toDataURL('image/jpeg', 0.6);
    }
    stopStream();
    setCaptured(dataUrl);
  };

  const handleRetake = () => {
    setCaptured(null);
    void startCamera();
  };

  const handleClose = () => {
    if (submitting) return;
    stopStream();
    onCancel();
  };

  return (
    <Modal
      open={open}
      onClose={handleClose}
      title={title}
      maxWidth="max-w-md"
      footer={
        captured ? (
          <div className="grid grid-cols-2 gap-2 sm:flex sm:items-center sm:justify-end">
            <button
              type="button"
              onClick={handleRetake}
              disabled={submitting}
              className="btn-secondary flex items-center justify-center gap-1.5"
            >
              <RotateCcw className="w-4 h-4" />
              {t('attendance.photo.retake')}
            </button>
            <button
              type="button"
              onClick={() => onConfirm(captured)}
              disabled={submitting}
              className="btn-primary justify-center"
            >
              {submitting ? t('common.saving') : t('attendance.photo.confirmUse')}
            </button>
          </div>
        ) : (
          <div className="flex flex-col-reverse sm:flex-row sm:items-center sm:justify-end gap-2">
            <button
              type="button"
              onClick={handleClose}
              disabled={submitting}
              className="btn-secondary w-full sm:w-auto"
            >
              {t('common.cancel')}
            </button>
            {!required && (
              <button
                type="button"
                onClick={() => {
                  stopStream();
                  onConfirm(null);
                }}
                disabled={submitting}
                className="btn-secondary w-full sm:w-auto"
              >
                {t('attendance.photo.skipOptional')}
              </button>
            )}
            {!cameraError && (
              <button
                type="button"
                onClick={handleCapture}
                disabled={starting || submitting}
                className="btn-primary w-full sm:w-auto flex items-center justify-center gap-2"
              >
                <Camera className="w-4 h-4" />
                {starting ? t('common.loading') : t('attendance.photo.capture')}
              </button>
            )}
          </div>
        )
      }
    >
      <div className="space-y-3">
        {description && (
          <p className="text-sm text-[var(--muted-foreground)]">{description}</p>
        )}

        <div className="relative overflow-hidden rounded-xl bg-slate-950 aspect-[4/3] flex items-center justify-center border border-[var(--border)]">
          {captured ? (
            <img
              src={captured}
              alt={t('attendance.photo.previewAlt')}
              className="w-full h-full object-cover"
            />
          ) : cameraError ? (
            <div className="p-6 text-center text-sm text-amber-200 flex flex-col items-center gap-3">
              <TriangleAlert className="w-6 h-6 text-amber-400" />
              <p>{cameraError}</p>
              <button
                type="button"
                onClick={() => void startCamera()}
                className="min-h-11 px-4 py-2 rounded-lg bg-white/15 hover:bg-white/25 text-xs font-medium text-white"
              >
                {t('common.retry')}
              </button>
            </div>
          ) : (
            <video
              ref={videoRef}
              autoPlay
              playsInline
              muted
              className="w-full h-full object-cover scale-x-[-1]"
            />
          )}
        </div>
      </div>
    </Modal>
  );
}
