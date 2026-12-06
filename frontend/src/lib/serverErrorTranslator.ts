import type { ServerErrorPattern } from '@/i18n/serverErrorMap';

interface LoadedServerErrorMap {
  keys: Record<string, string>;
  patterns: ServerErrorPattern[];
}

let loadedMap: LoadedServerErrorMap | null = null;
let loadPromise: Promise<void> | null = null;

export function isServerErrorMapLoaded(): boolean {
  return loadedMap !== null;
}

export function resetServerErrorMapForTest(): void {
  loadedMap = null;
  loadPromise = null;
}

export function preloadServerErrorMap(): Promise<void> {
  if (loadedMap) return Promise.resolve();
  if (!loadPromise) {
    loadPromise = import('@/i18n/serverErrorMap')
      .then((mod) => {
        loadedMap = {
          keys: mod.SERVER_ERROR_KEYS,
          patterns: mod.SERVER_ERROR_PATTERNS,
        };
      })
      .catch(() => {
        loadPromise = null;
      });
  }
  return loadPromise;
}

export function translateServerMessageWithMap(
  msg: string,
  translate: (key: string, vars?: Record<string, unknown>) => string,
): string {
  if (!loadedMap) {
    void preloadServerErrorMap();
    return msg;
  }
  const key = loadedMap.keys[msg];
  if (key) return translate(key);
  for (const { re, key: pKey, args } of loadedMap.patterns) {
    const m = msg.match(re);
    if (m) {
      const vars = Object.fromEntries(args.map((a, i) => [a, m[i + 1]]));
      return translate(pKey, vars);
    }
  }
  return msg;
}
