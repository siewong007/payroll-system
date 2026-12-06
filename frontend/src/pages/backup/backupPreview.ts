export interface RawBackupMetadata {
  format_version?: unknown;
  exported_at?: unknown;
  source_company_name?: unknown;
  record_counts?: Record<string, unknown>;
  export_warnings?: unknown;
}

/**
 * Extract the top-level `"metadata": { ... }` object from a leading slice of a
 * backup JSON file without parsing multi-megabyte data arrays into memory.
 */
export function extractBackupMetadataPreview(headText: string): RawBackupMetadata | undefined {
  const rootStart = headText.indexOf('{');
  if (rootStart === -1) return undefined;

  let i = rootStart + 1;
  const len = headText.length;

  const skipWs = () => {
    while (i < len) {
      const c = headText.charCodeAt(i);
      if (c === 32 || c === 9 || c === 10 || c === 13) i += 1;
      else break;
    }
  };

  const readJsonStringEnd = (startQuoteIdx: number): number => {
    let idx = startQuoteIdx + 1;
    while (idx < len) {
      const ch = headText.charCodeAt(idx);
      if (ch === 92 /* '\\' */) {
        idx += 2;
      } else if (ch === 34 /* '"' */) {
        return idx;
      } else {
        idx += 1;
      }
    }
    return -1;
  };

  const skipValue = (): number => {
    skipWs();
    if (i >= len) return -1;
    const ch = headText.charCodeAt(i);
    if (ch === 34 /* '"' */) {
      const end = readJsonStringEnd(i);
      if (end === -1) return -1;
      i = end + 1;
      return i;
    }
    if (ch === 123 /* '{' */ || ch === 91 /* '[' */) {
      const start = i;
      let depth = 0;
      while (i < len) {
        const c = headText.charCodeAt(i);
        if (c === 34 /* '"' */) {
          const end = readJsonStringEnd(i);
          if (end === -1) return -1;
          i = end + 1;
          continue;
        }
        if (c === 123 || c === 91) {
          depth += 1;
        } else if (c === 125 || c === 93) {
          depth -= 1;
          if (depth === 0) {
            i += 1;
            return start;
          }
        }
        i += 1;
      }
      return -1;
    }
    while (i < len) {
      const c = headText.charCodeAt(i);
      if (c === 44 /* ',' */ || c === 125 /* '}' */ || c === 93 /* ']' */ || c <= 32) break;
      i += 1;
    }
    return i;
  };

  while (i < len) {
    skipWs();
    if (i >= len || headText.charCodeAt(i) === 125 /* '}' */) break;
    if (headText.charCodeAt(i) === 44 /* ',' */) {
      i += 1;
      continue;
    }
    if (headText.charCodeAt(i) !== 34 /* '"' */) break;
    const keyEnd = readJsonStringEnd(i);
    if (keyEnd === -1) return undefined;
    let keyName: string;
    try {
      keyName = JSON.parse(headText.slice(i, keyEnd + 1)) as string;
    } catch {
      return undefined;
    }
    i = keyEnd + 1;
    skipWs();
    if (i >= len || headText.charCodeAt(i) !== 58 /* ':' */) return undefined;
    i += 1;
    skipWs();
    if (keyName === 'metadata') {
      if (i >= len || headText.charCodeAt(i) !== 123 /* '{' */) return undefined;
      const objStart = i;
      if (skipValue() === -1) return undefined;
      try {
        const parsed = JSON.parse(headText.slice(objStart, i)) as unknown;
        if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
          return parsed as RawBackupMetadata;
        }
      } catch {
        return undefined;
      }
      return undefined;
    }
    if (skipValue() === -1) return undefined;
  }

  return undefined;
}
