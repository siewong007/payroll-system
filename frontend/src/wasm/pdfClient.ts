import api from '@/api/client';
import {
  isWasmDomainEnabled,
  LazyWasmWorker,
  WasmUnavailableError,
} from './workerClient';

export const CLIENT_MAX_BULK_PAYSLIPS = 500;
export const CLIENT_MAX_BATCH_EA = 300;
const PDF_WORKER_IDLE_MS = 120_000;
const SINGLE_PDF_TIMEOUT_MS = 30_000;
const BULK_PDF_TIMEOUT_MS = 120_000;
const MAX_LOGO_CACHE_ENTRIES = 8;

export interface PdfRenderCallOptions {
  signal?: AbortSignal;
  onProgress?: (done: number, total: number) => void;
}

export interface PayslipCompanyInfo {
  name: string;
  registration_no?: string | null;
  address?: string | null;
  logo_url?: string | null;
  payslip_pdf_password_mode?: string;
}

export interface PayslipRenderPayload {
  company: PayslipCompanyInfo;
  data: {
    employee_number?: string;
    [key: string]: unknown;
  };
  lines: unknown[];
  filename: string;
  pdf_user_password?: string | null;
  [key: string]: unknown;
}

export interface BulkPayslipsRenderPayload {
  company: PayslipCompanyInfo;
  items: unknown[];
  [key: string]: unknown;
}

export interface BulkPayslipsRenderResponse {
  exceeds_cap: boolean;
  total_count: number;
  payload: BulkPayslipsRenderPayload | null;
}

export interface EaFormRenderPayload {
  employee_number?: string;
  employee_name?: string;
  tax_year?: number;
  [key: string]: unknown;
}

export interface BatchEaRenderResponse {
  exceeds_cap: boolean;
  year: number;
  total_count: number;
  items: EaFormRenderPayload[];
}

export interface FormERenderPayload {
  tax_year?: number;
  [key: string]: unknown;
}

export interface Cp22RenderPayload {
  employee_number?: string;
  employee_name?: string;
  [key: string]: unknown;
}

export interface Cp22aRenderPayload {
  base: Cp22RenderPayload;
  tax_year?: number;
  [key: string]: unknown;
}

let workerClient: LazyWasmWorker | null = null;
const logoCache = new Map<string, Uint8Array | null>();

export function clearPdfLogoCache(): void {
  logoCache.clear();
}

if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('payrollmy:auth-scope-changed', clearPdfLogoCache);
}

export function terminatePdfWorker(): void {
  workerClient?.terminate();
  workerClient = null;
}

function getPdfWorker(): LazyWasmWorker {
  if (!workerClient) {
    workerClient = new LazyWasmWorker(
      () => new Worker(new URL('./pdfWorker.ts', import.meta.url), { type: 'module' }),
      {
        idleMs: PDF_WORKER_IDLE_MS,
        defaultTimeoutMs: SINGLE_PDF_TIMEOUT_MS,
      },
    );
  }
  return workerClient;
}

export function sanitizePdfFilenameSegment(value: string | null | undefined): string {
  return (value ?? '').replace(/[^A-Za-z0-9_-]/g, '');
}

export function isPdfDownloadAborted(err: unknown): boolean {
  if (typeof err === 'object' && err !== null) {
    const maybeErr = err as { name?: unknown; code?: unknown };
    if (
      maybeErr.name === 'AbortError' ||
      maybeErr.name === 'CanceledError' ||
      maybeErr.code === 'ERR_CANCELED'
    ) {
      return true;
    }
  }
  return false;
}

export function assertPdfWasmSupported(): void {
  if (
    !isWasmDomainEnabled('pdf') ||
    typeof Worker === 'undefined' ||
    typeof WebAssembly === 'undefined'
  ) {
    throw new WasmUnavailableError('PDF WebAssembly worker is unavailable or disabled'); // i18n-ok
  }
}

export function containsCjkCharacters(text: string): boolean {
  for (let i = 0; i < text.length; ) {
    const cp = text.codePointAt(i);
    if (cp === undefined) break;
    if (
      (cp >= 0x2e80 && cp <= 0x9fff) ||
      (cp >= 0xf900 && cp <= 0xfaff) ||
      (cp >= 0xac00 && cp <= 0xd7af) ||
      (cp >= 0x3000 && cp <= 0x30ff) ||
      (cp >= 0xff00 && cp <= 0xffef) ||
      (cp >= 0x20000 && cp <= 0x2fa1f)
    ) {
      return true;
    }
    i += cp > 0xffff ? 2 : 1;
  }
  return false;
}

function assertNoCjkFallbackNeeded(serializedJson: string): void {
  if (containsCjkCharacters(serializedJson)) {
    throw new WasmUnavailableError('CJK characters require server PDF renderer'); // i18n-ok
  }
}

function normalizeLocalUploadApiPath(logoUrl: string | null | undefined): string | null {
  const trimmed = logoUrl?.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('/api/uploads/')) {
    return trimmed.slice('/api'.length);
  }
  if (trimmed.startsWith('uploads/')) {
    return `/${trimmed}`;
  }
  return null;
}

export async function fetchCachedCompanyLogo(
  logoUrl: string | null | undefined,
  signal?: AbortSignal,
): Promise<Uint8Array | null> {
  const apiPath = normalizeLocalUploadApiPath(logoUrl);
  if (!apiPath) return null;

  if (logoCache.has(apiPath)) {
    return logoCache.get(apiPath) ?? null;
  }

  try {
    const res = await api.get<ArrayBuffer>(apiPath, {
      responseType: 'arraybuffer',
      signal,
    });
    const bytes = new Uint8Array(res.data);
    if (logoCache.size >= MAX_LOGO_CACHE_ENTRIES) {
      const oldestKey = logoCache.keys().next().value;
      if (oldestKey !== undefined) {
        logoCache.delete(oldestKey);
      }
    }
    logoCache.set(apiPath, bytes.length > 0 ? bytes : null);
    return bytes.length > 0 ? bytes : null;
  } catch (err) {
    if (signal?.aborted) {
      throw err;
    }
    logoCache.set(apiPath, null);
    return null;
  }
}

function cloneForTransfer(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const copy = new Uint8Array(new ArrayBuffer(bytes.byteLength));
  copy.set(bytes);
  return copy;
}

function toStrictUint8Array(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  if (
    bytes.buffer instanceof ArrayBuffer &&
    bytes.byteOffset === 0 &&
    bytes.byteLength === bytes.buffer.byteLength
  ) {
    return bytes as Uint8Array<ArrayBuffer>;
  }
  return cloneForTransfer(bytes);
}

export async function renderPayslipPdfInWorker(
  payload: PayslipRenderPayload,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  const payloadJson = JSON.stringify(payload);
  assertNoCjkFallbackNeeded(payloadJson);

  const logo = await fetchCachedCompanyLogo(payload.company?.logo_url, opts.signal);
  const logoCopy = logo ? cloneForTransfer(logo) : null;
  const result = await getPdfWorker().call<
    { payloadJson: string; logo: Uint8Array<ArrayBuffer> | null },
    Uint8Array
  >(
    'payslip',
    { payloadJson, logo: logoCopy },
    {
      signal: opts.signal,
      timeoutMs: SINGLE_PDF_TIMEOUT_MS,
      transfer: logoCopy ? [logoCopy.buffer] : undefined,
    },
  );
  return toStrictUint8Array(result);
}

export async function renderBulkPayslipsPdfInWorker(
  response: BulkPayslipsRenderResponse,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  if (
    response.exceeds_cap ||
    !response.payload ||
    response.total_count > CLIENT_MAX_BULK_PAYSLIPS ||
    response.payload.items.length > CLIENT_MAX_BULK_PAYSLIPS
  ) {
    throw new WasmUnavailableError('Bulk payslip batch exceeds client WASM cap'); // i18n-ok
  }

  const payloadJson = JSON.stringify(response.payload);
  assertNoCjkFallbackNeeded(payloadJson);

  const logo = await fetchCachedCompanyLogo(response.payload.company?.logo_url, opts.signal);
  const logoCopy = logo ? cloneForTransfer(logo) : null;
  const result = await getPdfWorker().call<
    { payloadJson: string; logo: Uint8Array<ArrayBuffer> | null },
    Uint8Array
  >(
    'bulkPayslips',
    { payloadJson, logo: logoCopy },
    {
      signal: opts.signal,
      onProgress: opts.onProgress,
      timeoutMs: BULK_PDF_TIMEOUT_MS,
      transfer: logoCopy ? [logoCopy.buffer] : undefined,
    },
  );
  return toStrictUint8Array(result);
}

export async function renderEaFormPdfInWorker(
  data: EaFormRenderPayload,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  const dataJson = JSON.stringify(data);
  assertNoCjkFallbackNeeded(dataJson);

  const result = await getPdfWorker().call<{ dataJson: string }, Uint8Array>(
    'eaForm',
    { dataJson },
    { signal: opts.signal, timeoutMs: SINGLE_PDF_TIMEOUT_MS },
  );
  return toStrictUint8Array(result);
}

export async function renderBatchEaZipInWorker(
  response: BatchEaRenderResponse,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  if (
    response.exceeds_cap ||
    response.total_count > CLIENT_MAX_BATCH_EA ||
    response.items.length > CLIENT_MAX_BATCH_EA
  ) {
    throw new WasmUnavailableError('Batch EA ZIP exceeds client WASM cap'); // i18n-ok
  }

  const itemsJson = JSON.stringify(response.items);
  assertNoCjkFallbackNeeded(itemsJson);

  const result = await getPdfWorker().call<{ year: number; itemsJson: string }, Uint8Array>(
    'batchEaZip',
    { year: response.year, itemsJson },
    {
      signal: opts.signal,
      onProgress: opts.onProgress,
      timeoutMs: BULK_PDF_TIMEOUT_MS,
    },
  );
  return toStrictUint8Array(result);
}

export async function renderFormEPdfInWorker(
  summary: FormERenderPayload,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  const summaryJson = JSON.stringify(summary);
  assertNoCjkFallbackNeeded(summaryJson);

  const result = await getPdfWorker().call<{ summaryJson: string }, Uint8Array>(
    'formE',
    { summaryJson },
    { signal: opts.signal, timeoutMs: SINGLE_PDF_TIMEOUT_MS },
  );
  return toStrictUint8Array(result);
}

export async function renderCp22PdfInWorker(
  data: Cp22RenderPayload,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  const dataJson = JSON.stringify(data);
  assertNoCjkFallbackNeeded(dataJson);

  const result = await getPdfWorker().call<{ dataJson: string }, Uint8Array>(
    'cp22',
    { dataJson },
    { signal: opts.signal, timeoutMs: SINGLE_PDF_TIMEOUT_MS },
  );
  return toStrictUint8Array(result);
}

export async function renderCp22aPdfInWorker(
  data: Cp22aRenderPayload,
  opts: PdfRenderCallOptions = {},
): Promise<Uint8Array<ArrayBuffer>> {
  assertPdfWasmSupported();
  const dataJson = JSON.stringify(data);
  assertNoCjkFallbackNeeded(dataJson);

  const result = await getPdfWorker().call<{ dataJson: string }, Uint8Array>(
    'cp22a',
    { dataJson },
    { signal: opts.signal, timeoutMs: SINGLE_PDF_TIMEOUT_MS },
  );
  return toStrictUint8Array(result);
}
