import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  isWasmDomainEnabled,
  LazyWasmWorker,
  runWithFallback,
  type WorkerProgressEvent,
  type WorkerRequest,
  type WorkerResponse,
} from '@/wasm/workerClient';

class MockWorker {
  onmessage: ((event: MessageEvent<WorkerResponse<unknown> | WorkerProgressEvent>) => void) | null =
    null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  onmessageerror: ((event: MessageEvent<unknown>) => void) | null = null;
  posted: Array<{ data: unknown; transfer?: Transferable[] }> = [];
  terminated = false;

  postMessage(data: unknown, transfer?: Transferable[]): void {
    this.posted.push({ data, transfer });
  }

  terminate(): void {
    this.terminated = true;
  }

  emitMessage(data: WorkerResponse<unknown> | WorkerProgressEvent): void {
    this.onmessage?.({ data } as MessageEvent<WorkerResponse<unknown> | WorkerProgressEvent>);
  }

  emitError(message: string): { preventDefault: ReturnType<typeof vi.fn> } {
    const preventDefault = vi.fn();
    this.onerror?.({ message, preventDefault } as unknown as ErrorEvent);
    return { preventDefault };
  }
}

describe('workerClient', () => {
  beforeEach(() => {
    vi.stubGlobal('Worker', MockWorker);
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('lazily constructs the worker, reuses it across calls, and terminates on idle', async () => {
    vi.useFakeTimers();
    const workers: MockWorker[] = [];
    const factory = vi.fn(() => {
      const w = new MockWorker();
      workers.push(w);
      return w as unknown as Worker;
    });

    const client = new LazyWasmWorker(factory, { idleMs: 500 });
    expect(factory).not.toHaveBeenCalled();

    const p1 = client.call<{ x: number }, number>('double', { x: 2 });
    expect(factory).toHaveBeenCalledTimes(1);
    const req1 = workers[0].posted[0].data as WorkerRequest<{ x: number }>;
    workers[0].emitMessage({ id: req1.id, ok: true, result: 4 });
    await expect(p1).resolves.toBe(4);

    const p2 = client.call<{ x: number }, number>('double', { x: 5 });
    expect(factory).toHaveBeenCalledTimes(1);
    const req2 = workers[0].posted[1].data as WorkerRequest<{ x: number }>;
    workers[0].emitMessage({ id: req2.id, ok: true, result: 10 });
    await expect(p2).resolves.toBe(10);

    await vi.advanceTimersByTimeAsync(500);
    expect(workers[0].terminated).toBe(true);
  });

  it('streams progress events before resolving final result', async () => {
    const workers: MockWorker[] = [];
    const client = new LazyWasmWorker(() => {
      const w = new MockWorker();
      workers.push(w);
      return w as unknown as Worker;
    });

    const updates: Array<[number, number]> = [];
    const p = client.call('batch', { count: 2 }, {
      onProgress: (done, total) => updates.push([done, total]),
    });

    const req = workers[0].posted[0].data as WorkerRequest<unknown>;
    workers[0].emitMessage({ id: req.id, progress: { done: 1, total: 2 } });
    workers[0].emitMessage({ id: req.id, progress: { done: 2, total: 2 } });
    workers[0].emitMessage({ id: req.id, ok: true, result: 'done' });

    await expect(p).resolves.toBe('done');
    expect(updates).toEqual([
      [1, 2],
      [2, 2],
    ]);
  });

  it('cancels on AbortSignal, terminates the worker, and creates a fresh worker on retry', async () => {
    const workers: MockWorker[] = [];
    const client = new LazyWasmWorker(() => {
      const w = new MockWorker();
      workers.push(w);
      return w as unknown as Worker;
    });

    const ac = new AbortController();
    const p1 = client.call('slow', {}, { signal: ac.signal });
    ac.abort();

    await expect(p1).rejects.toMatchObject({ name: 'AbortError' });
    expect(workers[0].terminated).toBe(true);

    const p2 = client.call('fast', {});
    expect(workers).toHaveLength(2);
    const req2 = workers[1].posted[0].data as WorkerRequest<unknown>;
    workers[1].emitMessage({ id: req2.id, ok: true, result: 'ok' });
    await expect(p2).resolves.toBe('ok');
  });

  it('rejects and terminates worker when timeout expires', async () => {
    vi.useFakeTimers();
    const workers: MockWorker[] = [];
    const client = new LazyWasmWorker(() => {
      const w = new MockWorker();
      workers.push(w);
      return w as unknown as Worker;
    });

    const p = client.call('hang', {}, { timeoutMs: 250 });
    const assertion = expect(p).rejects.toThrow(/timed out/i);
    await vi.advanceTimersByTimeAsync(250);
    await assertion;
    expect(workers[0].terminated).toBe(true);
  });

  it('evaluates VITE_DISABLE_WASM_DOMAINS toggles accurately', () => {
    expect(isWasmDomainEnabled('qr', '')).toBe(true);
    expect(isWasmDomainEnabled('qr', 'pdf, calc')).toBe(true);
    expect(isWasmDomainEnabled('qr', 'pdf, qr')).toBe(false);
    expect(isWasmDomainEnabled('pdf', 'all')).toBe(false);
  });

  it('runWithFallback handles happy path, missing Worker, disabled domain, errors, and AbortError', async () => {
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.stubGlobal('Worker', MockWorker);

    await expect(
      runWithFallback(
        async () => 'wasm-ok',
        async () => 'server-ok',
        { domain: 'qr', op: 'decode', disabledCsv: '' },
      ),
    ).resolves.toBe('wasm-ok');

    await expect(
      runWithFallback(
        async () => 'wasm-ok',
        async () => 'server-ok',
        { domain: 'qr', op: 'decode', disabledCsv: 'qr' },
      ),
    ).resolves.toBe('server-ok');

    await expect(
      runWithFallback(
        async () => {
          throw new Error('trap');
        },
        async () => 'server-ok',
        { domain: 'pdf', op: 'render', disabledCsv: '' },
      ),
    ).resolves.toBe('server-ok');

    const abortErr = new DOMException('Aborted', 'AbortError');
    const fallbackSpy = vi.fn(async () => 'server-ok');
    await expect(
      runWithFallback(
        async () => {
          throw abortErr;
        },
        fallbackSpy,
        { domain: 'pdf', op: 'render', disabledCsv: '' },
      ),
    ).rejects.toMatchObject({ name: 'AbortError' });
    expect(fallbackSpy).not.toHaveBeenCalled();

    vi.stubGlobal('Worker', undefined);
    await expect(
      runWithFallback(
        async () => 'wasm-ok',
        async () => 'server-ok',
        { domain: 'qr', op: 'decode', disabledCsv: '' },
      ),
    ).resolves.toBe('server-ok');

    expect(warnSpy).toHaveBeenCalledTimes(3);
  });

  it('isolates concurrent aborts so unrelated callers fall back instead of receiving AbortError', async () => {
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const workers: MockWorker[] = [];
    const client = new LazyWasmWorker(() => {
      const w = new MockWorker();
      workers.push(w);
      return w as unknown as Worker;
    });

    const acA = new AbortController();
    const callA = client.call('opA', {}, { signal: acA.signal });
    const callB = runWithFallback(
      () => client.call('opB', {}),
      async () => 'server-fallback-b',
      { domain: 'pdf', op: 'opB', disabledCsv: '' },
    );

    acA.abort();

    await expect(callA).rejects.toMatchObject({ name: 'AbortError' });
    await expect(callB).resolves.toBe('server-fallback-b');
    expect(workers[0].terminated).toBe(true);
    expect(warnSpy).toHaveBeenCalledTimes(1);
  });

  it('prevents default on worker errors, ignores stale dying worker errors, and respawns on fatal trap responses', async () => {
    const workers: MockWorker[] = [];
    const client = new LazyWasmWorker(() => {
      const w = new MockWorker();
      workers.push(w);
      return w as unknown as Worker;
    });

    const p1 = client.call('trap', {});
    const staleOnError = workers[0].onerror;
    const req1 = workers[0].posted[0].data as WorkerRequest<unknown>;
    workers[0].emitMessage({
      id: req1.id,
      ok: false,
      error: 'WebAssembly.RuntimeError: unreachable',
      fatal: true,
    });
    await expect(p1).rejects.toThrow(/unreachable/i);
    expect(workers[0].terminated).toBe(true);
    expect(workers[0].onerror).toBeNull();

    const p2 = client.call('recover', {});
    expect(workers).toHaveLength(2);
    // Late error from dying worker[0] must not disturb active worker[1]
    const preventDefault = vi.fn();
    staleOnError?.({ message: 'stale crash', preventDefault } as unknown as ErrorEvent);
    expect(preventDefault).toHaveBeenCalledTimes(1);
    expect(workers[1].terminated).toBe(false);

    const req2 = workers[1].posted[0].data as WorkerRequest<unknown>;
    workers[1].emitMessage({ id: req2.id, ok: true, result: 'ok-2' });
    await expect(p2).resolves.toBe('ok-2');

    // Error on active worker[1] calls preventDefault and rejects active call
    const p3 = client.call('crash', {});
    const activeErr = workers[1].emitError('boom');
    expect(activeErr.preventDefault).toHaveBeenCalledTimes(1);
    await expect(p3).rejects.toThrow(/boom/);
  });
});
