import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import api, { setAccessToken } from '@/api/client';
import { downloadRunPayslips } from '@/api/payroll';
import * as downloadLib from '@/lib/download';
import {
  clearPdfLogoCache,
  CLIENT_MAX_BATCH_EA,
  CLIENT_MAX_BULK_PAYSLIPS,
  containsCjkCharacters,
  fetchCachedCompanyLogo,
  renderBatchEaZipInWorker,
  renderBulkPayslipsPdfInWorker,
  renderPayslipPdfInWorker,
  terminatePdfWorker,
} from '@/wasm/pdfClient';
import { WasmUnavailableError, type WorkerProgressEvent, type WorkerRequest, type WorkerResponse } from '@/wasm/workerClient';

class MockPdfWorker {
  static instances: MockPdfWorker[] = [];
  onmessage: ((event: MessageEvent<WorkerResponse<Uint8Array> | WorkerProgressEvent>) => void) | null =
    null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  onmessageerror: ((event: MessageEvent<unknown>) => void) | null = null;
  posted: Array<{ data: WorkerRequest<unknown>; transfer?: Transferable[] }> = [];
  terminated = false;

  constructor() {
    MockPdfWorker.instances.push(this);
  }

  postMessage(data: WorkerRequest<unknown>, transfer?: Transferable[]): void {
    this.posted.push({ data, transfer });
  }

  terminate(): void {
    this.terminated = true;
  }

  emitProgress(id: string, done: number, total: number): void {
    this.onmessage?.({
      data: { id, progress: { done, total } },
    } as MessageEvent<WorkerProgressEvent>);
  }

  emitResult(id: string, bytes: Uint8Array): void {
    this.onmessage?.({
      data: { id, ok: true, result: bytes },
    } as MessageEvent<WorkerResponse<Uint8Array>>);
  }
}

describe('pdfClient', () => {
  beforeEach(() => {
    MockPdfWorker.instances = [];
    clearPdfLogoCache();
    terminatePdfWorker();
    vi.stubGlobal('Worker', MockPdfWorker);
    vi.stubGlobal('WebAssembly', {});
  });

  afterEach(() => {
    terminatePdfWorker();
    clearPdfLogoCache();
    setAccessToken(null);
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('throws WasmUnavailableError when batch exceeds client caps', async () => {
    await expect(
      renderBulkPayslipsPdfInWorker({
        exceeds_cap: true,
        total_count: CLIENT_MAX_BULK_PAYSLIPS + 1,
        payload: null,
      }),
    ).rejects.toBeInstanceOf(WasmUnavailableError);

    await expect(
      renderBatchEaZipInWorker({
        exceeds_cap: false,
        year: 2026,
        total_count: CLIENT_MAX_BATCH_EA + 1,
        items: [],
      }),
    ).rejects.toBeInstanceOf(WasmUnavailableError);
    expect(MockPdfWorker.instances).toHaveLength(0);
  });

  it('caches company logo fetches per auth identity and clears cache on identity switch', async () => {
    const getSpy = vi.spyOn(api, 'get').mockResolvedValue({
      data: new Uint8Array([137, 80, 78, 71]).buffer,
    } as never);

    const first = await fetchCachedCompanyLogo('/api/uploads/company_logo.png');
    const second = await fetchCachedCompanyLogo('/api/uploads/company_logo.png');
    expect(first).toEqual(new Uint8Array([137, 80, 78, 71]));
    expect(second).toEqual(new Uint8Array([137, 80, 78, 71]));
    expect(getSpy).toHaveBeenCalledTimes(1);
    expect(getSpy).toHaveBeenCalledWith('/uploads/company_logo.png', expect.objectContaining({
      responseType: 'arraybuffer',
    }));

    // Switching JWT subject clears the cached company logo
    const payloadB64 = btoa(JSON.stringify({ sub: 'user-2', role: 'admin', company_id: 'c2' }));
    setAccessToken(`hdr.${payloadB64}.sig`);

    await fetchCachedCompanyLogo('/api/uploads/company_logo.png');
    expect(getSpy).toHaveBeenCalledTimes(2);
  });

  it('falls back to server when CJK glyphs are present without bundled CJK font', async () => {
    expect(containsCjkCharacters('Ahmad bin Ali')).toBe(false);
    expect(containsCjkCharacters('陈大文')).toBe(true);

    await expect(
      renderPayslipPdfInWorker({
        data: { employee_number: 'E001' },
        company: { name: '测试科技有限公司' },
        lines: [],
        filename: 'payslip_E001.pdf',
        pdf_user_password: null,
      }),
    ).rejects.toBeInstanceOf(WasmUnavailableError);
    expect(MockPdfWorker.instances).toHaveLength(0);
  });

  it('streams worker progress updates for batch EA ZIP and resolves strict Uint8Array', async () => {
    const progressCalls: Array<[number, number]> = [];
    const promise = renderBatchEaZipInWorker(
      {
        exceeds_cap: false,
        year: 2026,
        total_count: 2,
        items: [{ employee_number: 'E001' }, { employee_number: 'E002' }],
      },
      { onProgress: (done, total) => progressCalls.push([done, total]) },
    );

    expect(MockPdfWorker.instances).toHaveLength(1);
    const worker = MockPdfWorker.instances[0];
    const req = worker.posted[0].data;
    expect(req.op).toBe('batchEaZip');

    worker.emitProgress(req.id, 1, 2);
    worker.emitProgress(req.id, 2, 2);
    worker.emitResult(req.id, new Uint8Array([0x50, 0x4b, 0x03, 0x04]));

    const bytes = await promise;
    expect(progressCalls).toEqual([
      [1, 2],
      [2, 2],
    ]);
    expect(Array.from(bytes)).toEqual([0x50, 0x4b, 0x03, 0x04]);
  });

  it('transfers a fresh copy of the cached logo so subsequent payslips keep the logo bytes', async () => {
    vi.spyOn(api, 'get').mockResolvedValue({
      data: new Uint8Array([1, 2, 3, 4]).buffer,
    } as never);

    const p1 = renderPayslipPdfInWorker({
      data: { employee_number: 'E001' },
      company: { name: 'Acme Sdn Bhd', logo_url: '/api/uploads/acme.png' },
      lines: [],
      filename: 'payslip_E001.pdf',
      pdf_user_password: null,
    });
    await vi.waitFor(() => expect(MockPdfWorker.instances[0]?.posted.length).toBe(1));
    const w = MockPdfWorker.instances[0];
    const req1 = w.posted[0].data as WorkerRequest<{ logo: Uint8Array | null }>;
    w.emitResult(req1.id, new Uint8Array([37, 80, 68, 70]));
    await p1;

    const p2 = renderPayslipPdfInWorker({
      data: { employee_number: 'E001' },
      company: { name: 'Acme Sdn Bhd', logo_url: '/api/uploads/acme.png' },
      lines: [],
      filename: 'payslip_E001.pdf',
      pdf_user_password: null,
    });
    await vi.waitFor(() => expect(w.posted.length).toBe(2));
    const req2 = w.posted[1].data as WorkerRequest<{ logo: Uint8Array | null }>;
    expect(Array.from(req2.payload.logo ?? [])).toEqual([1, 2, 3, 4]);
    expect(req2.payload.logo).not.toBe(req1.payload.logo);
    w.emitResult(req2.id, new Uint8Array([37, 80, 68, 70]));
    await p2;
  });

  it('uses /render-data + worker for downloadRunPayslips, falls back on cap overflow, and never falls back after abort', async () => {
    const blobSpy = vi.spyOn(downloadLib, 'triggerBlobDownload').mockImplementation(() => {});
    const getSpy = vi.spyOn(api, 'get');

    // 1. Happy WASM worker path
    getSpy.mockResolvedValueOnce({
      data: {
        exceeds_cap: false,
        total_count: 1,
        payload: { company: { name: 'Aurelia Tech' }, items: [{}] },
      },
    } as never);

    const progress: Array<[number, number]> = [];
    const runPromise = downloadRunPayslips('run-1', {
      onProgress: (done, total) => progress.push([done, total]),
    });
    await vi.waitFor(() => expect(MockPdfWorker.instances[0]?.posted.length).toBe(1));
    const worker = MockPdfWorker.instances[0];
    const req = worker.posted[0].data;
    expect(req.op).toBe('bulkPayslips');
    worker.emitProgress(req.id, 1, 1);
    worker.emitResult(req.id, new Uint8Array([37, 80, 68, 70, 45]));
    await runPromise;

    expect(progress).toEqual([[1, 1]]);
    expect(getSpy).toHaveBeenCalledWith('/payroll/runs/run-1/payslips/render-data', {
      params: { max_items: CLIENT_MAX_BULK_PAYSLIPS },
    });
    expect(blobSpy).toHaveBeenCalledWith(
      expect.any(Uint8Array),
      'payslips_run-1.pdf',
      'application/pdf',
    );

    // 2. Cap overflow triggers automatic fallback to binary /pdf endpoint
    getSpy.mockReset();
    blobSpy.mockClear();
    getSpy.mockResolvedValueOnce({
      data: { exceeds_cap: true, total_count: 501, payload: null },
    } as never);
    getSpy.mockResolvedValueOnce({
      data: new Blob(['server-pdf']),
      headers: {},
    } as never);

    await downloadRunPayslips('run-big');
    expect(getSpy).toHaveBeenNthCalledWith(1, '/payroll/runs/run-big/payslips/render-data', {
      params: { max_items: CLIENT_MAX_BULK_PAYSLIPS },
    });
    expect(getSpy).toHaveBeenNthCalledWith(2, '/payroll/runs/run-big/payslips/pdf', {
      responseType: 'blob',
    });

    // 3. Aborted call throws AbortError and never falls back to server
    getSpy.mockReset();
    const controller = new AbortController();
    getSpy.mockResolvedValueOnce({
      data: {
        exceeds_cap: false,
        total_count: 1,
        payload: { company: { name: 'Aurelia Tech' }, items: [{}] },
      },
    } as never);
    const abortedPromise = downloadRunPayslips('run-abort', { signal: controller.signal });
    await vi.waitFor(() => expect(worker.posted.length).toBe(2));
    controller.abort();
    await expect(abortedPromise).rejects.toMatchObject({ name: 'AbortError' });
    expect(getSpy).toHaveBeenCalledTimes(1);
  });
});
