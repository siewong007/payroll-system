import init, {
  init_fonts,
  render_batch_ea_zip,
  render_bulk_payslips_pdf,
  render_cp22_pdf,
  render_cp22a_pdf,
  render_ea_form_pdf,
  render_form_e_pdf,
  render_payslip_pdf,
} from './generated/payroll-pdf-wasm/payroll_pdf_wasm.js';
import { PDF_FONT_URLS } from './fontAssets';
import type { WorkerProgressEvent, WorkerRequest, WorkerResponse } from './workerClient';

type PdfWorkerPayload =
  | { payloadJson: string; logo?: Uint8Array | null }
  | { dataJson: string }
  | { year: number; itemsJson: string }
  | { summaryJson: string };

interface WorkerScope {
  onmessage: ((event: MessageEvent<WorkerRequest<PdfWorkerPayload>>) => void) | null;
  postMessage: (
    message: WorkerResponse<Uint8Array> | WorkerProgressEvent,
    transfer?: Transferable[],
  ) => void;
}

const scope = self as unknown as WorkerScope;

let initPromise: Promise<void> | null = null;

async function fetchFontBytes(url: string): Promise<Uint8Array> {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`Failed to fetch PDF font asset: HTTP ${response.status}`); // i18n-ok
  }
  return new Uint8Array(await response.arrayBuffer());
}

function ensureInitialized(): Promise<void> {
  if (!initPromise) {
    initPromise = Promise.all([
      init(),
      fetchFontBytes(PDF_FONT_URLS.regular),
      fetchFontBytes(PDF_FONT_URLS.bold),
    ])
      .then(([, regular, bold]) => {
        init_fonts(regular, bold, null);
      })
      .catch((err: unknown) => {
        initPromise = null;
        throw err;
      });
  }
  return initPromise;
}

function isFatalWasmTrap(err: unknown, message: string): boolean {
  if (typeof WebAssembly !== 'undefined' && err instanceof WebAssembly.RuntimeError) {
    return true;
  }
  return /unreachable|memory access out of bounds|table index is out of bounds/i.test(message);
}

function toTransferableBytes(bytes: Uint8Array): Uint8Array {
  if (bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength) {
    return bytes;
  }
  return new Uint8Array(bytes);
}

scope.onmessage = (event: MessageEvent<WorkerRequest<PdfWorkerPayload>>) => {
  const { id, op, payload } = event.data;

  const emitProgress = (done: number, total: number) => {
    scope.postMessage({ id, progress: { done, total } });
  };

  void ensureInitialized()
    .then(() => {
      switch (op) {
        case 'payslip': {
          const p = payload as { payloadJson: string; logo?: Uint8Array | null };
          return render_payslip_pdf(p.payloadJson, p.logo ?? null);
        }
        case 'bulkPayslips': {
          const p = payload as { payloadJson: string; logo?: Uint8Array | null };
          return render_bulk_payslips_pdf(p.payloadJson, p.logo ?? null, emitProgress);
        }
        case 'eaForm': {
          const p = payload as { dataJson: string };
          return render_ea_form_pdf(p.dataJson);
        }
        case 'batchEaZip': {
          const p = payload as { year: number; itemsJson: string };
          return render_batch_ea_zip(p.year, p.itemsJson, emitProgress);
        }
        case 'formE': {
          const p = payload as { summaryJson: string };
          return render_form_e_pdf(p.summaryJson);
        }
        case 'cp22': {
          const p = payload as { dataJson: string };
          return render_cp22_pdf(p.dataJson);
        }
        case 'cp22a': {
          const p = payload as { dataJson: string };
          return render_cp22a_pdf(p.dataJson);
        }
        default:
          throw new Error(`Unsupported PDF worker operation: ${op}`); // i18n-ok
      }
    })
    .then((raw) => {
      const transferable = toTransferableBytes(raw);
      scope.postMessage({ id, ok: true, result: transferable }, [transferable.buffer]);
    })
    .catch((err: unknown) => {
      const message = err instanceof Error ? err.message : String(err || 'PDF WASM render failed'); // i18n-ok
      const fatal = isFatalWasmTrap(err, message);
      if (fatal) {
        initPromise = null;
      }
      scope.postMessage({ id, ok: false, error: message, fatal });
    });
};
