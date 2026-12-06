import { LazyWasmWorker } from './workerClient';

const COLD_INIT_TIMEOUT_MS = 15_000;
const WARM_DECODE_TIMEOUT_MS = 3_000;

let qrWorkerInstance: LazyWasmWorker | null = null;
let workerWarmed = false;

function getQrWorker(): LazyWasmWorker {
  if (!qrWorkerInstance) {
    workerWarmed = false;
    qrWorkerInstance = new LazyWasmWorker(
      () => new Worker(new URL('./qrWorker.ts', import.meta.url), { type: 'module' }),
      {
        idleMs: 120_000,
        defaultTimeoutMs: COLD_INIT_TIMEOUT_MS,
        onTerminate: () => {
          workerWarmed = false;
        },
      },
    );
  }
  return qrWorkerInstance;
}

function safeTransferBuffer(view: ArrayBufferView): Transferable[] {
  if (view.byteOffset === 0 && view.byteLength === view.buffer.byteLength) {
    return [view.buffer];
  }
  return [];
}

async function runDecodeCall<TReq>(
  op: string,
  payload: TReq,
  transfer: Transferable[],
  signal?: AbortSignal,
): Promise<string | null> {
  const timeoutMs = workerWarmed ? WARM_DECODE_TIMEOUT_MS : COLD_INIT_TIMEOUT_MS;
  try {
    const result = await getQrWorker().call<TReq, string | null>(op, payload, {
      transfer,
      signal,
      timeoutMs,
    });
    workerWarmed = true;
    return result;
  } catch (err) {
    workerWarmed = false;
    throw err;
  }
}

export function decodeQrLuma(
  width: number,
  height: number,
  luma: Uint8Array,
  signal?: AbortSignal,
): Promise<string | null> {
  return runDecodeCall('decode', { width, height, luma }, safeTransferBuffer(luma), signal);
}

export function decodeQrRgba(
  width: number,
  height: number,
  rgba: Uint8Array,
  signal?: AbortSignal,
): Promise<string | null> {
  return runDecodeCall('decodeRgba', { width, height, rgba }, safeTransferBuffer(rgba), signal);
}

export function decodeQrBitmap(
  bitmap: ImageBitmap,
  signal?: AbortSignal,
): Promise<string | null> {
  return runDecodeCall('decodeBitmap', { bitmap }, [bitmap], signal);
}

export function terminateQrDecoder(): void {
  workerWarmed = false;
  qrWorkerInstance?.terminate();
  qrWorkerInstance = null;
}
