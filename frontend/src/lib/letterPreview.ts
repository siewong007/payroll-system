/** Builds the sandboxed iframe `srcDoc` HTML document for letter previews. */
export function buildLetterPreviewSrcDoc(bodyHtml: string): string {
  return `<!doctype html><html><head><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; style-src 'sha256-x7vUoRQ2a/OAIfwu4ysTZD6MMR1msFWWpvIH/WkIHh4='; img-src 'none';"><style>body{margin:16px;font-family:Inter,system-ui,-apple-system,sans-serif;font-size:14px;line-height:1.6;color:#111827;background:#ffffff;overflow-wrap:anywhere;word-break:break-word;}</style></head><body>${bodyHtml}</body></html>`;
}
