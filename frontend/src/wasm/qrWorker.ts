import init, {
  decode_qr_luma,
  decode_qr_rgba,
} from './generated/payroll-qr-wasm/payroll_qr_wasm.js';
import type { WorkerRequest, WorkerResponse } from './workerClient';

type QrDecodePayload =
  | { width: number; height: number; luma: Uint8Array }
  | { width: number; height: number; rgba: Uint8Array }
  | { bitmap: ImageBitmap };

interface WorkerScope {
  onmessage: ((event: MessageEvent<WorkerRequest<QrDecodePayload>>) => void) | null;
  postMessage: (message: WorkerResponse<string | null>) => void;
}

const scope = self as unknown as WorkerScope;

let initPromise: Promise<unknown> | null = null;
let scratchCanvas: OffscreenCanvas | null = null;
let scratchCtx: OffscreenCanvasRenderingContext2D | null = null;

function ensureInitialized(): Promise<unknown> {
  if (!initPromise) {
    initPromise = init().catch((err) => {
      initPromise = null;
      throw err;
    });
  }
  return initPromise;
}

function getScratchCtx(width: number, height: number): OffscreenCanvasRenderingContext2D {
  if (!scratchCanvas || scratchCanvas.width !== width || scratchCanvas.height !== height) {
    scratchCanvas = new OffscreenCanvas(width, height);
    scratchCtx = scratchCanvas.getContext('2d', { willReadFrequently: true });
  }
  if (!scratchCtx) {
    throw new Error('OffscreenCanvas 2D context unavailable'); // i18n-ok
  }
  return scratchCtx;
}

function isFatalWasmTrap(err: unknown, message: string): boolean {
  if (typeof WebAssembly !== 'undefined' && err instanceof WebAssembly.RuntimeError) {
    return true;
  }
  return /unreachable|memory access out of bounds|table index is out of bounds/i.test(message);
}

scope.onmessage = (event: MessageEvent<WorkerRequest<QrDecodePayload>>) => {
  const { id, op, payload } = event.data;
  if (op !== 'decode' && op !== 'decodeRgba' && op !== 'decodeBitmap') {
    if (payload && 'bitmap' in payload && payload.bitmap) {
      payload.bitmap.close();
    }
    scope.postMessage({
      id,
      ok: false,
      error: `Unsupported QR worker operation: ${op}`, // i18n-ok
    });
    return;
  }

  void ensureInitialized()
    .then(() => {
      if (op === 'decode') {
        const p = payload as { width: number; height: number; luma: Uint8Array };
        return decode_qr_luma(p.width, p.height, p.luma) ?? null;
      }
      if (op === 'decodeRgba') {
        const p = payload as { width: number; height: number; rgba: Uint8Array };
        return decode_qr_rgba(p.width, p.height, p.rgba) ?? null;
      }
      const p = payload as { bitmap: ImageBitmap };
      try {
        const w = p.bitmap.width;
        const h = p.bitmap.height;
        if (w <= 0 || h <= 0) return null;
        const ctx = getScratchCtx(w, h);
        ctx.drawImage(p.bitmap, 0, 0, w, h);
        const imageData = ctx.getImageData(0, 0, w, h).data;
        const rgba = new Uint8Array(imageData.buffer, imageData.byteOffset, imageData.byteLength);
        return decode_qr_rgba(w, h, rgba) ?? null;
      } finally {
        p.bitmap.close();
      }
    })
    .then((result) => {
      scope.postMessage({ id, ok: true, result });
    })
    .catch((err: unknown) => {
      if (op === 'decodeBitmap' && payload && 'bitmap' in payload) {
        try {
          payload.bitmap.close();
        } catch {
          /* already closed */
        }
      }
      const message = err instanceof Error ? err.message : 'QR WASM decode failed'; // i18n-ok
      const fatal = isFatalWasmTrap(err, message);
      if (fatal) {
        initPromise = null;
      }
      scope.postMessage({ id, ok: false, error: message, fatal });
    });
};
