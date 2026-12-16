import { useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Loader2, RefreshCw } from 'lucide-react';

/**
 * Cloudflare Turnstile widget, loaded straight from
 * challenges.cloudflare.com — no wrapper dependency. Renders nothing when
 * VITE_TURNSTILE_SITE_KEY is unset, matching the backend's
 * skip-when-unconfigured behaviour, so dev/CI never see a captcha.
 *
 * Tokens are single-use and expire (~300 s): after every request that sent
 * one, the parent must consume it and call `ref.current?.reset()` so the
 * widget mints a fresh token for the next attempt.
 */

const SCRIPT_SRC = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
const SCRIPT_SELECTOR = 'script[data-turnstile-widget]';
const SCRIPT_LOAD_TIMEOUT_MS = 10_000;
const SCRIPT_RETRY_DELAY_MS = 250;
const COMPACT_WIDTH_THRESHOLD_PX = 300;
const VIEWPORT_COMPACT_FALLBACK_PX = 380;

interface TurnstileApi {
  render: (container: HTMLElement, options: Record<string, unknown>) => string;
  reset: (widgetId: string) => void;
  remove: (widgetId: string) => void;
  getResponse: (widgetId: string) => string | undefined;
}

declare global {
  interface Window {
    turnstile?: TurnstileApi;
  }
}

export interface TurnstileWidgetRef {
  reset: () => void;
  retry: () => void;
  markSlow?: () => void;
  getPhase?: () => WidgetPhase;
}

type WidgetPhase = 'loading' | 'ready' | 'verified' | 'expired' | 'failed';
type WidgetSize = 'flexible' | 'compact';

interface TurnstileWidgetProps {
  onVerify: (token: string) => void;
  onExpire?: () => void;
  onError?: (code?: string) => void;
  action?: string;
  ref?: React.Ref<TurnstileWidgetRef>;
}

let inFlightScriptLoad: Promise<TurnstileApi> | null = null;
let inFlightScriptEl: HTMLScriptElement | null = null;

function removeManagedScripts(): void {
  if (typeof document === 'undefined') return;
  document.querySelectorAll<HTMLScriptElement>(SCRIPT_SELECTOR).forEach((node) => {
    node.remove();
  });
}

function getUsableTurnstile(): TurnstileApi | null {
  if (typeof window === 'undefined') return null;
  const api = window.turnstile;
  if (api && typeof api.render === 'function') {
    return api;
  }
  return null;
}

function attemptScriptInjection(): Promise<TurnstileApi> {
  const existingApi = getUsableTurnstile();
  if (existingApi) {
    return Promise.resolve(existingApi);
  }

  // Clear any stale/orphaned script tag that finished without registering window.turnstile.
  removeManagedScripts();

  return new Promise<TurnstileApi>((resolve, reject) => {
    const script = document.createElement('script');
    script.src = SCRIPT_SRC;
    script.async = true;
    script.defer = true;
    script.dataset.turnstileWidget = 'true';

    let settled = false;
    let timerId: number | null = null;

    const cleanup = (removeNode: boolean) => {
      if (timerId !== null) {
        window.clearTimeout(timerId);
        timerId = null;
      }
      script.removeEventListener('load', handleLoad);
      script.removeEventListener('error', handleError);
      if (inFlightScriptEl === script) {
        inFlightScriptEl = null;
      }
      if (removeNode) {
        script.remove();
      }
    };

    const fail = (reason: string) => {
      if (settled) return;
      settled = true;
      cleanup(true);
      reject(new Error(reason));
    };

    const handleLoad = () => {
      if (settled) return;
      const api = getUsableTurnstile();
      if (api) {
        settled = true;
        cleanup(false);
        resolve(api);
      } else {
        fail('Turnstile script loaded without window.turnstile');
      }
    };

    const handleError = () => {
      fail('Turnstile script failed to load');
    };

    timerId = window.setTimeout(() => {
      fail('Turnstile script load timed out');
    }, SCRIPT_LOAD_TIMEOUT_MS);

    script.addEventListener('load', handleLoad);
    script.addEventListener('error', handleError);
    inFlightScriptEl = script;
    document.head.appendChild(script);
  });
}

function loadTurnstileScript(): Promise<TurnstileApi> {
  const existingApi = getUsableTurnstile();
  if (existingApi) {
    return Promise.resolve(existingApi);
  }
  if (inFlightScriptLoad && inFlightScriptEl && !inFlightScriptEl.isConnected) {
    inFlightScriptLoad = null;
    inFlightScriptEl = null;
  }
  if (inFlightScriptLoad) {
    return inFlightScriptLoad;
  }

  const loadPromise = (async () => {
    try {
      return await attemptScriptInjection();
    } catch {
      await new Promise<void>((resolve) => {
        window.setTimeout(resolve, SCRIPT_RETRY_DELAY_MS);
      });
      return await attemptScriptInjection();
    }
  })().finally(() => {
    if (inFlightScriptLoad === loadPromise) {
      inFlightScriptLoad = null;
    }
  });
  inFlightScriptLoad = loadPromise;

  return loadPromise;
}

function measureAvailableWidth(element: HTMLElement | null): number {
  if (!element) return 0;
  const rectWidth = typeof element.getBoundingClientRect === 'function' ? element.getBoundingClientRect().width : 0;
  return rectWidth || element.clientWidth || 0;
}

function isHiddenByStyle(element: HTMLElement | null): boolean {
  if (!element || typeof window === 'undefined' || typeof window.getComputedStyle !== 'function') {
    return false;
  }
  const style = window.getComputedStyle(element);
  return style.display === 'none' || style.visibility === 'hidden';
}

function resolveWidgetSize(measuredWidth: number): WidgetSize {
  if (measuredWidth > 0) {
    return measuredWidth < COMPACT_WIDTH_THRESHOLD_PX ? 'compact' : 'flexible';
  }
  const isNarrowViewport =
    typeof window !== 'undefined' && window.innerWidth > 0 && window.innerWidth < VIEWPORT_COMPACT_FALLBACK_PX;
  return isNarrowViewport ? 'compact' : 'flexible';
}

export function TurnstileWidget({ onVerify, onExpire, onError, action, ref }: TurnstileWidgetProps) {
  const { t } = useTranslation();
  // Read per render (not module scope) so vi.stubEnv works in tests.
  const sitekey = import.meta.env.VITE_TURNSTILE_SITE_KEY as string | undefined;
  const outerRef = useRef<HTMLDivElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const widgetId = useRef<string | null>(null);
  const generationRef = useRef(0);
  const lastReportedErrorRef = useRef<string | null>(null);
  const [phase, setPhase] = useState<WidgetPhase>('loading');
  const phaseRef = useRef<WidgetPhase>('loading');
  const [showRetryHint, setShowRetryHint] = useState(false);
  const [sizeMode, setSizeMode] = useState<WidgetSize>(() => resolveWidgetSize(0));
  const [mountAttempt, setMountAttempt] = useState(0);

  const updatePhase = useCallback((next: WidgetPhase) => {
    phaseRef.current = next;
    setPhase(next);
  }, []);

  // Latest callbacks — the widget is rendered once and must not be torn down
  // and re-created every time a parent re-renders with a new closure.
  const callbacks = useRef({ onVerify, onExpire, onError });
  useEffect(() => {
    callbacks.current = { onVerify, onExpire, onError };
  });

  const triggerFullRetry = useCallback(() => {
    generationRef.current += 1;
    lastReportedErrorRef.current = null;
    setShowRetryHint(false);
    const currentId = widgetId.current;
    widgetId.current = null;
    if (currentId != null) {
      try {
        getUsableTurnstile()?.remove(currentId);
      } catch {
        // Ignore SDK cleanup throws before remounting.
      }
    }
    containerRef.current?.replaceChildren();
    updatePhase('loading');
    setMountAttempt((n) => n + 1);
  }, [updatePhase]);

  const triggerReset = useCallback(() => {
    const api = getUsableTurnstile();
    const currentId = widgetId.current;
    if (api && currentId != null) {
      try {
        lastReportedErrorRef.current = null;
        setShowRetryHint(false);
        updatePhase('ready');
        api.reset(currentId);
        return;
      } catch {
        // Fall through to full remount recovery if SDK reset throws.
      }
    }
    triggerFullRetry();
  }, [triggerFullRetry, updatePhase]);

  useImperativeHandle(
    ref,
    () => ({
      reset: triggerReset,
      retry: triggerFullRetry,
      markSlow: () => {
        if (phaseRef.current !== 'verified' && phaseRef.current !== 'failed') {
          setShowRetryHint(true);
        }
      },
      getPhase: () => phaseRef.current,
    }),
    [triggerFullRetry, triggerReset],
  );

  useEffect(() => {
    if (!sitekey) return;
    let cancelled = false;
    const gen = ++generationRef.current;
    lastReportedErrorRef.current = null;
    setShowRetryHint(false);
    updatePhase('loading');

    let resizeObserver: ResizeObserver | null = null;

    const renderWidget = async () => {
      let api: TurnstileApi;
      try {
        api = await loadTurnstileScript();
      } catch {
        if (cancelled || gen !== generationRef.current) return;
        updatePhase('failed');
        lastReportedErrorRef.current = 'script_load_failed';
        callbacks.current.onError?.('script_load_failed');
        return;
      }

      if (cancelled || gen !== generationRef.current || !containerRef.current || widgetId.current != null) {
        return;
      }

      const mountNow = () => {
        if (cancelled || gen !== generationRef.current || !containerRef.current || widgetId.current != null) {
          return;
        }
        const width = measureAvailableWidth(outerRef.current);
        const resolvedSize = resolveWidgetSize(width);
        setSizeMode(resolvedSize);

        const isDark =
          typeof document !== 'undefined' && document.documentElement.classList.contains('dark');

        try {
          containerRef.current.replaceChildren();
          const renderedId = api.render(containerRef.current, {
            sitekey,
            theme: isDark ? 'dark' : 'light',
            size: resolvedSize,
            ...(action ? { action } : {}),
            callback: (token: string) => {
              if (cancelled || gen !== generationRef.current) return;
              lastReportedErrorRef.current = null;
              setShowRetryHint(false);
              updatePhase('verified');
              callbacks.current.onVerify(token);
            },
            'expired-callback': () => {
              if (cancelled || gen !== generationRef.current) return;
              updatePhase('expired');
              callbacks.current.onExpire?.();
            },
            'timeout-callback': () => {
              if (cancelled || gen !== generationRef.current) return;
              updatePhase('expired');
              callbacks.current.onExpire?.();
            },
            'error-callback': (code?: string) => {
              if (cancelled || gen !== generationRef.current) return;
              const normalized = code ? String(code) : 'widget_error';
              if (lastReportedErrorRef.current === normalized && phaseRef.current === 'failed') {
                return;
              }
              lastReportedErrorRef.current = normalized;
              updatePhase('failed');
              callbacks.current.onError?.(normalized);
            },
          });
          if (!renderedId) {
            throw new Error('Turnstile render returned empty widget id');
          }
          widgetId.current = renderedId;
          if (phaseRef.current === 'loading') {
            updatePhase('ready');
          }
        } catch {
          if (cancelled || gen !== generationRef.current) return;
          widgetId.current = null;
          updatePhase('failed');
          lastReportedErrorRef.current = 'render_failed';
          callbacks.current.onError?.('render_failed');
        }
      };

      const scheduleMount = () => {
        if (cancelled || gen !== generationRef.current) return;
        // Never call turnstile.ready() on an async/defer script: Turnstile's SDK
        // rejects that combination (error 3857), whereas script onload already
        // guarantees window.turnstile.render is ready.
        mountNow();
      };

      const outerEl = outerRef.current;
      const initialWidth = measureAvailableWidth(outerEl);
      if (initialWidth === 0 && isHiddenByStyle(outerEl) && typeof ResizeObserver === 'function' && outerEl) {
        resizeObserver = new ResizeObserver(() => {
          if (cancelled || gen !== generationRef.current) return;
          const w = measureAvailableWidth(outerRef.current);
          if (w > 0 && !isHiddenByStyle(outerRef.current)) {
            resizeObserver?.disconnect();
            resizeObserver = null;
            scheduleMount();
          }
        });
        resizeObserver.observe(outerEl);
        return;
      }

      scheduleMount();
    };

    void renderWidget();

    return () => {
      cancelled = true;
      generationRef.current += 1;
      resizeObserver?.disconnect();
      resizeObserver = null;
      const currentId = widgetId.current;
      widgetId.current = null;
      if (currentId != null) {
        try {
          getUsableTurnstile()?.remove(currentId);
        } catch {
          // Ignore SDK cleanup errors on unmount.
        }
      }
    };
  }, [sitekey, action, mountAttempt, updatePhase]);

  // Recover cleanly when a mobile PWA resumes after expiration or failure.
  useEffect(() => {
    if (!sitekey || typeof document === 'undefined') return;
    const handleVisibilityChange = () => {
      if (document.visibilityState !== 'visible') return;
      const currentPhase = phaseRef.current;
      if (currentPhase === 'failed' || currentPhase === 'expired') {
        triggerFullRetry();
      } else if (currentPhase !== 'loading' && (!getUsableTurnstile() || widgetId.current == null)) {
        triggerFullRetry();
      }
    };
    document.addEventListener('visibilitychange', handleVisibilityChange);
    return () => {
      document.removeEventListener('visibilitychange', handleVisibilityChange);
    };
  }, [sitekey, triggerFullRetry]);

  if (!sitekey) return null;

  return (
    <div ref={outerRef} className="w-full max-w-full overflow-hidden flex flex-col items-center gap-2">
      <div
        ref={containerRef}
        className={
          sizeMode === 'compact'
            ? 'mx-auto min-h-[140px] w-fit max-w-full'
            : 'w-full min-h-[65px] max-w-full'
        }
        style={phase === 'failed' ? { display: 'none' } : undefined}
      />
      {phase === 'loading' && (
        <div
          role="status"
          aria-live="polite"
          className="inline-flex items-center gap-2 text-xs text-[var(--muted-foreground)]"
        >
          <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" aria-hidden="true" />
          <span>{t('auth.verificationLoading')}</span>
        </div>
      )}
      {phase !== 'failed' && phase !== 'verified' && showRetryHint && (
        <button
          type="button"
          onClick={triggerFullRetry}
          className="inline-flex items-center gap-1.5 min-h-9 px-3 rounded-md bg-[var(--card)] border border-[var(--border)] text-xs font-medium text-[var(--foreground)] hover:bg-[var(--surface-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
        >
          <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
          {t('auth.verificationRetry')}
        </button>
      )}
      {phase === 'failed' && (
        <div
          role="status"
          aria-live="polite"
          className="w-full rounded-lg border border-amber-200 dark:border-amber-500/30 bg-amber-50/80 dark:bg-amber-500/10 px-3 py-2.5 flex flex-col sm:flex-row items-center justify-between gap-2 text-xs"
        >
          <span className="text-amber-900 dark:text-amber-200 text-center sm:text-left">
            {t('auth.verificationFailed')}
          </span>
          <button
            type="button"
            onClick={triggerFullRetry}
            className="inline-flex items-center gap-1.5 min-h-9 px-3 rounded-md bg-[var(--card)] border border-[var(--border)] font-medium text-[var(--foreground)] hover:bg-[var(--surface-subtle)] shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          >
            <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
            {t('auth.verificationRetry')}
          </button>
        </div>
      )}
    </div>
  );
}
