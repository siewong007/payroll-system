import { useCallback, useSyncExternalStore } from 'react';

interface MediaQueryStore {
  subscribe: (listener: () => void) => () => void;
  getSnapshot: () => boolean;
}

const stores = new Map<string, MediaQueryStore>();
let cachedMatchMediaRef: typeof window.matchMedia | null = null;

function ensureStoreRegistryFresh() {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    stores.clear();
    cachedMatchMediaRef = null;
    return false;
  }
  if (window.matchMedia !== cachedMatchMediaRef) {
    stores.clear();
    cachedMatchMediaRef = window.matchMedia;
  }
  return true;
}

function getMediaQueryStore(query: string): MediaQueryStore | null {
  if (!ensureStoreRegistryFresh()) return null;

  let store = stores.get(query);
  if (store) return store;

  let media: MediaQueryList | null = null;
  let current = false;
  const listeners = new Set<() => void>();

  const onChange = (event: MediaQueryListEvent) => {
    current = event.matches;
    listeners.forEach((listener) => listener());
  };

  store = {
    subscribe: (listener) => {
      if (listeners.size === 0) {
        media = window.matchMedia(query);
        current = media.matches;
        if (typeof media.addEventListener === 'function') {
          media.addEventListener('change', onChange);
        } else {
          media.addListener?.(onChange);
        }
      }
      listeners.add(listener);

      return () => {
        listeners.delete(listener);
        if (listeners.size === 0 && media) {
          if (typeof media.removeEventListener === 'function') {
            media.removeEventListener('change', onChange);
          } else {
            media.removeListener?.(onChange);
          }
          media = null;
        }
      };
    },
    getSnapshot: () => {
      if (media) {
        current = media.matches;
        return current;
      }
      return window.matchMedia(query).matches;
    },
  };

  stores.set(query, store);
  return store;
}

/**
 * Tracks a CSS media query via a shared per-query `matchMedia` listener,
 * returning `defaultMatches` when `window.matchMedia` is unavailable (SSR / JSDOM).
 */
export function useMediaQuery(query: string, defaultMatches = true): boolean {
  const subscribe = useCallback(
    (onStoreChange: () => void) => {
      const store = getMediaQueryStore(query);
      return store ? store.subscribe(onStoreChange) : () => {};
    },
    [query],
  );

  const getSnapshot = useCallback(() => {
    const store = getMediaQueryStore(query);
    return store ? store.getSnapshot() : defaultMatches;
  }, [defaultMatches, query]);

  const getServerSnapshot = useCallback(() => defaultMatches, [defaultMatches]);

  return useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot);
}
