import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { decodeQrBitmap, decodeQrRgba } from '@/wasm/qrDecoder';
import { isWasmDomainEnabled } from '@/wasm/workerClient';

export type QrScannerPhase = 'idle' | 'starting' | 'scanning' | 'failed';

export interface UseQrCameraScannerOptions {
  enabled: boolean;
  paused?: boolean;
  facingMode: 'environment' | 'user';
  videoRef: RefObject<HTMLVideoElement | null>;
  onDecoded: (rawText: string) => void;
  onError?: (err: unknown) => void;
  onReady?: () => void;
  fps?: number;
}

export interface UseQrCameraScannerResult {
  phase: QrScannerPhase;
  torchAvailable: boolean;
  torchOn: boolean;
  toggleTorch: () => Promise<void>;
  retry: () => void;
}

interface BarcodeDetectorLike {
  detect: (source: HTMLVideoElement) => Promise<Array<{ rawValue?: string }>>;
}

interface BarcodeDetectorConstructorLike {
  new (options?: { formats?: string[] }): BarcodeDetectorLike;
  getSupportedFormats?: () => Promise<string[]>;
}

interface TorchCapabilities extends MediaTrackCapabilities {
  torch?: boolean;
}

const MAX_NATIVE_ERRORS_BEFORE_WASM = 3;
const MAX_WASM_ERRORS_BEFORE_FAIL = 5;

async function createNativeQrDetector(): Promise<BarcodeDetectorLike | null> {
  const ctor = (
    globalThis as unknown as { BarcodeDetector?: BarcodeDetectorConstructorLike }
  ).BarcodeDetector;
  if (typeof ctor !== 'function') return null;

  try {
    if (typeof ctor.getSupportedFormats === 'function') {
      const supported = await ctor.getSupportedFormats();
      if (!supported.includes('qr_code')) return null;
    }
    return new ctor({ formats: ['qr_code'] });
  } catch {
    return null;
  }
}

export function useQrCameraScanner(
  options: UseQrCameraScannerOptions,
): UseQrCameraScannerResult {
  const {
    enabled,
    paused = false,
    facingMode,
    videoRef,
    onDecoded,
    onError,
    onReady,
    fps = 5,
  } = options;

  const [phase, setPhase] = useState<QrScannerPhase>(enabled ? 'starting' : 'idle');
  const [torchAvailable, setTorchAvailable] = useState(false);
  const [torchOn, setTorchOn] = useState(false);
  const [attempt, setAttempt] = useState(0);

  const trackRef = useRef<MediaStreamTrack | null>(null);
  const torchOnRef = useRef(torchOn);
  const pausedRef = useRef(paused);
  const onDecodedRef = useRef(onDecoded);
  const onErrorRef = useRef(onError);
  const onReadyRef = useRef(onReady);

  useEffect(() => {
    torchOnRef.current = torchOn;
    pausedRef.current = paused;
    onDecodedRef.current = onDecoded;
    onErrorRef.current = onError;
    onReadyRef.current = onReady;
  });

  const retry = useCallback(() => {
    setTorchAvailable(false);
    setTorchOn(false);
    setPhase('starting');
    setAttempt((n) => n + 1);
  }, []);

  const toggleTorch = useCallback(async () => {
    const track = trackRef.current;
    if (!track) return;
    const next = !torchOnRef.current;
    try {
      await track.applyConstraints({
        advanced: [{ torch: next } as MediaTrackConstraintSet],
      });
      if (trackRef.current !== track) return;
      setTorchOn(next);
    } catch {
      if (trackRef.current === track) {
        setTorchAvailable(false);
      }
    }
  }, []);

  useEffect(() => {
    if (!enabled) {
      setPhase('idle');
      setTorchAvailable(false);
      setTorchOn(false);
      trackRef.current = null;
      return;
    }

    let cancelled = false;
    let stream: MediaStream | null = null;
    let intervalId: ReturnType<typeof setInterval> | null = null;
    let canvas: HTMLCanvasElement | null = null;
    let cachedCtx: CanvasRenderingContext2D | null = null;
    let decoding = false;
    let nativeErrors = 0;
    let wasmErrors = 0;
    let wasmWarned = false;
    const abortController = new AbortController();

    setPhase('starting');
    setTorchAvailable(false);
    setTorchOn(false);

    const stopResources = () => {
      abortController.abort();
      if (intervalId !== null) {
        clearInterval(intervalId);
        intervalId = null;
      }
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
        canvas = null;
      }
      cachedCtx = null;
      if (stream) {
        for (const track of stream.getTracks()) {
          track.stop();
        }
        stream = null;
      }
      trackRef.current = null;
      const videoEl = videoRef.current;
      if (videoEl && 'srcObject' in videoEl) {
        videoEl.srcObject = null;
      }
    };

    const failScanner = (err: unknown) => {
      if (cancelled) return;
      cancelled = true;
      stopResources();
      setPhase('failed');
      onErrorRef.current?.(err);
    };

    const start = async () => {
      try {
        if (
          typeof navigator === 'undefined' ||
          !navigator.mediaDevices ||
          typeof navigator.mediaDevices.getUserMedia !== 'function'
        ) {
          throw new Error('Camera API unavailable'); // i18n-ok
        }

        const mediaStream = await navigator.mediaDevices.getUserMedia({
          video: {
            facingMode,
            width: { ideal: 1280 },
            height: { ideal: 720 },
          },
          audio: false,
        });

        if (cancelled) {
          for (const track of mediaStream.getTracks()) {
            track.stop();
          }
          return;
        }

        stream = mediaStream;
        const primaryTrack = mediaStream.getVideoTracks()[0] ?? null;
        trackRef.current = primaryTrack;

        const videoEl = videoRef.current;
        if (videoEl) {
          videoEl.srcObject = mediaStream;
          await videoEl.play().catch(() => undefined);
        }

        if (cancelled) {
          stopResources();
          return;
        }

        try {
          const caps = primaryTrack?.getCapabilities?.() as TorchCapabilities | undefined;
          if (caps && 'torch' in caps && caps.torch) {
            setTorchAvailable(true);
          }
        } catch {
          /* capability probing is best-effort */
        }

        let activeNativeDetector = await createNativeQrDetector();
        if (cancelled) {
          stopResources();
          return;
        }

        const canUseWasm =
          isWasmDomainEnabled('qr') &&
          typeof Worker !== 'undefined' &&
          typeof WebAssembly !== 'undefined';

        if (!activeNativeDetector && !canUseWasm) {
          throw new Error('QR scanning is unavailable in this browser'); // i18n-ok
        }

        setPhase('scanning');
        onReadyRef.current?.();

        const intervalMs = Math.max(40, Math.round(1000 / Math.max(1, fps)));
        intervalId = setInterval(() => {
          if (
            cancelled ||
            decoding ||
            pausedRef.current ||
            (typeof document !== 'undefined' && document.visibilityState === 'hidden')
          ) {
            return;
          }
          const activeVideo = videoRef.current;
          if (!activeVideo || activeVideo.videoWidth <= 0 || activeVideo.videoHeight <= 0) {
            return;
          }

          if (activeNativeDetector) {
            decoding = true;
            const detector = activeNativeDetector;
            void detector
              .detect(activeVideo)
              .then((barcodes) => {
                nativeErrors = 0;
                if (cancelled) return;
                const match = barcodes.find(
                  (item) => typeof item.rawValue === 'string' && item.rawValue.length > 0,
                );
                if (match?.rawValue) {
                  onDecodedRef.current(match.rawValue);
                }
              })
              .catch((err: unknown) => {
                if (cancelled) return;
                nativeErrors += 1;
                if (nativeErrors >= MAX_NATIVE_ERRORS_BEFORE_WASM) {
                  activeNativeDetector = null;
                  if (!canUseWasm) {
                    failScanner(err);
                  } else {
                    console.warn('[wasm-fallback] domain=qr op=decode reason=native-detector-error');
                  }
                }
              })
              .finally(() => {
                decoding = false;
              });
            return;
          }

          if (!canUseWasm) {
            failScanner(new Error('QR scanning is unavailable in this browser')); // i18n-ok
            return;
          }

          const vw = activeVideo.videoWidth;
          const vh = activeVideo.videoHeight;
          const minDim = Math.min(vw, vh);
          const cropEdge = Math.min(minDim, Math.max(160, Math.round(minDim * 0.72)));
          const sx = Math.max(0, Math.floor((vw - cropEdge) / 2));
          const sy = Math.max(0, Math.floor((vh - cropEdge) / 2));
          const targetEdge = Math.min(384, cropEdge);
          if (targetEdge <= 0) return;

          const runWasmDecode = (): Promise<string | null> => {
            if (
              typeof createImageBitmap === 'function' &&
              typeof OffscreenCanvas !== 'undefined'
            ) {
              return createImageBitmap(activeVideo, sx, sy, cropEdge, cropEdge, {
                resizeWidth: targetEdge,
                resizeHeight: targetEdge,
              }).then((bitmap) => {
                if (cancelled || abortController.signal.aborted) {
                  bitmap.close();
                  return null;
                }
                return decodeQrBitmap(bitmap, abortController.signal).catch((err) => {
                  try {
                    bitmap.close();
                  } catch {
                    /* ignore if already transferred */
                  }
                  throw err;
                });
              });
            }

            if (!canvas) {
              canvas = document.createElement('canvas');
            }
            if (canvas.width !== targetEdge || canvas.height !== targetEdge) {
              canvas.width = targetEdge;
              canvas.height = targetEdge;
              cachedCtx = null;
            }
            if (!cachedCtx) {
              cachedCtx = canvas.getContext('2d', { willReadFrequently: true });
            }
            if (!cachedCtx) return Promise.resolve(null);

            cachedCtx.drawImage(
              activeVideo,
              sx,
              sy,
              cropEdge,
              cropEdge,
              0,
              0,
              targetEdge,
              targetEdge,
            );
            const rawRgba = cachedCtx.getImageData(0, 0, targetEdge, targetEdge).data;
            const rgba = new Uint8Array(
              rawRgba.buffer,
              rawRgba.byteOffset,
              rawRgba.byteLength,
            );
            return decodeQrRgba(targetEdge, targetEdge, rgba, abortController.signal);
          };

          decoding = true;
          void runWasmDecode()
            .then((decoded) => {
              wasmErrors = 0;
              if (!cancelled && decoded) {
                onDecodedRef.current(decoded);
              }
            })
            .catch((err: unknown) => {
              if (cancelled || abortController.signal.aborted) return;
              if (
                typeof err === 'object' &&
                err !== null &&
                'name' in err &&
                (err as { name?: unknown }).name === 'AbortError'
              ) {
                return;
              }
              wasmErrors += 1;
              if (!wasmWarned) {
                wasmWarned = true;
                console.warn('[wasm-fallback] domain=qr op=decode reason=worker-error');
              }
              if (wasmErrors >= MAX_WASM_ERRORS_BEFORE_FAIL) {
                failScanner(err);
              }
            })
            .finally(() => {
              decoding = false;
            });
        }, intervalMs);
      } catch (err) {
        failScanner(err);
      }
    };

    void start();

    return () => {
      cancelled = true;
      stopResources();
    };
  }, [enabled, facingMode, fps, attempt, videoRef]);

  return {
    phase,
    torchAvailable,
    torchOn,
    toggleTorch,
    retry,
  };
}
