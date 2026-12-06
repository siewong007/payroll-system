export type WasmDomain = 'qr' | 'pdf' | 'spreadsheet' | 'calc' | 'backup';

export interface WorkerRequest<TPayload> {
  id: string;
  op: string;
  payload: TPayload;
}

export interface WorkerProgressEvent {
  id: string;
  progress: {
    done: number;
    total: number;
  };
}

export interface WorkerResponse<TResult> {
  id: string;
  ok: boolean;
  result?: TResult;
  error?: string;
  fatal?: boolean;
}

export interface WorkerCallOptions {
  timeoutMs?: number;
  signal?: AbortSignal;
  transfer?: Transferable[];
  onProgress?: (done: number, total: number) => void;
}

export interface LazyWasmWorkerOptions {
  idleMs?: number;
  defaultTimeoutMs?: number;
  onTerminate?: () => void;
}

export class WasmUnavailableError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'WasmUnavailableError'; // i18n-ok
  }
}

interface PendingCall {
  resolve: (value: unknown) => void;
  reject: (reason: unknown) => void;
  onProgress?: (done: number, total: number) => void;
  timer?: ReturnType<typeof setTimeout>;
  cleanupAbort?: () => void;
}

function createAbortError(): DOMException {
  if (typeof DOMException === 'function') {
    return new DOMException('Aborted', 'AbortError');
  }
  const err = new Error('Aborted'); // i18n-ok
  err.name = 'AbortError'; // i18n-ok
  return err as unknown as DOMException;
}

function isAbortError(err: unknown): boolean {
  return (
    typeof err === 'object' &&
    err !== null &&
    'name' in err &&
    (err as { name?: unknown }).name === 'AbortError'
  );
}

let requestSeq = 0;

function nextRequestId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  requestSeq += 1;
  return `wasm-req-${Date.now()}-${requestSeq}`;
}

export function isWasmDomainEnabled(domain: WasmDomain, disabledCsv?: string): boolean {
  const raw =
    disabledCsv ??
    (import.meta.env.VITE_DISABLE_WASM_DOMAINS as string | undefined) ??
    '';
  if (!raw.trim()) return true;
  const disabled = new Set(
    raw
      .split(',')
      .map((item) => item.trim().toLowerCase())
      .filter(Boolean),
  );
  return !disabled.has(domain) && !disabled.has('all');
}

export class LazyWasmWorker {
  private readonly factory: () => Worker;
  private readonly idleMs: number;
  private readonly defaultTimeoutMs: number;
  private readonly onTerminate?: () => void;
  private worker: Worker | null = null;
  private idleTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly pending = new Map<string, PendingCall>();

  constructor(factory: () => Worker, options: LazyWasmWorkerOptions = {}) {
    this.factory = factory;
    this.idleMs = options.idleMs ?? 120_000;
    this.defaultTimeoutMs = options.defaultTimeoutMs ?? 30_000;
    this.onTerminate = options.onTerminate;
  }

  private clearIdleTimer(): void {
    if (this.idleTimer !== null) {
      clearTimeout(this.idleTimer);
      this.idleTimer = null;
    }
  }

  private scheduleIdleTimer(): void {
    this.clearIdleTimer();
    if (this.idleMs <= 0 || this.pending.size > 0 || !this.worker) return;
    this.idleTimer = setTimeout(() => {
      if (this.pending.size === 0) {
        this.terminate();
      }
    }, this.idleMs);
  }

  private ensureWorker(): Worker {
    if (this.worker) return this.worker;
    if (typeof Worker === 'undefined' || typeof WebAssembly === 'undefined') {
      throw new WasmUnavailableError('Web Workers or WebAssembly are unavailable'); // i18n-ok
    }

    const worker = this.factory();
    worker.onmessage = (event: MessageEvent<WorkerResponse<unknown> | WorkerProgressEvent>) => {
      if (this.worker !== worker) return;
      const data = event.data;
      if (!data || typeof data.id !== 'string') return;
      const entry = this.pending.get(data.id);
      if (!entry) return;

      if ('progress' in data && data.progress) {
        entry.onProgress?.(data.progress.done, data.progress.total);
        return;
      }

      const response = data as WorkerResponse<unknown>;
      if (!response.ok && response.fatal) {
        this.resetWithError(
          new Error('WASM worker restarted'), // i18n-ok
          data.id,
          new Error(response.error || 'WASM worker fatal error'), // i18n-ok
        );
        return;
      }

      this.settleCall(data.id, () => {
        if (response.ok) {
          entry.resolve(response.result);
        } else {
          entry.reject(new Error(response.error || 'WASM worker call failed')); // i18n-ok
        }
      });
    };

    worker.onerror = (event: ErrorEvent) => {
      event.preventDefault?.();
      if (this.worker !== worker) return;
      const reason = event.error instanceof Error
        ? event.error
        : new Error(event.message || 'WASM worker crashed'); // i18n-ok
      this.resetWithError(reason);
    };

    worker.onmessageerror = () => {
      if (this.worker !== worker) return;
      this.resetWithError(new Error('WASM worker message deserialization failed')); // i18n-ok
    };

    this.worker = worker;
    return worker;
  }

  private settleCall(id: string, finish: () => void): void {
    const entry = this.pending.get(id);
    if (!entry) return;
    this.pending.delete(id);
    if (entry.timer !== undefined) {
      clearTimeout(entry.timer);
    }
    entry.cleanupAbort?.();
    finish();
    this.scheduleIdleTimer();
  }

  private resetWithError(reason: unknown, primaryId?: string, primaryReason?: unknown): void {
    this.clearIdleTimer();
    const active = this.worker;
    this.worker = null;
    if (active) {
      this.onTerminate?.();
    }
    if (active) {
      active.onmessage = null;
      active.onerror = null;
      active.onmessageerror = null;
      active.terminate();
    }
    const entries = Array.from(this.pending.entries());
    this.pending.clear();
    for (const [entryId, entry] of entries) {
      if (entry.timer !== undefined) {
        clearTimeout(entry.timer);
      }
      entry.cleanupAbort?.();
      if (primaryId !== undefined && entryId === primaryId) {
        entry.reject(primaryReason);
      } else {
        entry.reject(reason);
      }
    }
  }

  call<TReq, TRes>(op: string, payload: TReq, opts: WorkerCallOptions = {}): Promise<TRes> {
    if (opts.signal?.aborted) {
      return Promise.reject(createAbortError());
    }

    this.clearIdleTimer();

    let worker: Worker;
    try {
      worker = this.ensureWorker();
    } catch (err) {
      return Promise.reject(err);
    }

    const id = nextRequestId();
    const timeoutMs = opts.timeoutMs ?? this.defaultTimeoutMs;

    return new Promise<TRes>((resolve, reject) => {
      const entry: PendingCall = {
        resolve: resolve as (value: unknown) => void,
        reject,
        onProgress: opts.onProgress,
      };

      if (timeoutMs > 0) {
        entry.timer = setTimeout(() => {
          if (!this.pending.has(id)) return;
          this.resetWithError(
            new Error('WASM worker restarted'), // i18n-ok
            id,
            new Error(`WASM worker timed out after ${timeoutMs}ms`), // i18n-ok
          );
        }, timeoutMs);
      }

      if (opts.signal) {
        const onAbort = () => {
          if (!this.pending.has(id)) return;
          this.resetWithError(
            new Error('WASM worker restarted'), // i18n-ok
            id,
            createAbortError(),
          );
        };
        opts.signal.addEventListener('abort', onAbort, { once: true });
        entry.cleanupAbort = () => opts.signal?.removeEventListener('abort', onAbort);
      }

      this.pending.set(id, entry);

      try {
        const message: WorkerRequest<TReq> = { id, op, payload };
        if (opts.transfer && opts.transfer.length > 0) {
          worker.postMessage(message, opts.transfer);
        } else {
          worker.postMessage(message);
        }
      } catch (err) {
        this.settleCall(id, () => reject(err));
      }
    });
  }

  terminate(): void {
    this.resetWithError(createAbortError());
  }
}

export async function runWithFallback<T>(
  wasmFn: () => Promise<T>,
  fallbackFn: () => Promise<T>,
  meta: {
    domain: WasmDomain;
    op: string;
    signal?: AbortSignal;
    disabledCsv?: string;
  },
): Promise<T> {
  if (meta.signal?.aborted) {
    throw createAbortError();
  }

  if (
    !isWasmDomainEnabled(meta.domain, meta.disabledCsv) ||
    typeof Worker === 'undefined' ||
    typeof WebAssembly === 'undefined'
  ) {
    console.warn(
      `[wasm-fallback] domain=${meta.domain} op=${meta.op} reason=unavailable-or-disabled`,
    );
    return fallbackFn();
  }

  try {
    return await wasmFn();
  } catch (err) {
    if (meta.signal?.aborted || isAbortError(err)) {
      throw err;
    }
    const reason = err instanceof Error ? err.name : 'unknown-error';
    console.warn(`[wasm-fallback] domain=${meta.domain} op=${meta.op} reason=${reason}`);
    return fallbackFn();
  }
}
