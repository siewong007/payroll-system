import { useCallback, useEffect, useRef } from 'react';
import type { TurnstileWidgetRef } from '@/components/security/TurnstileWidget';
import { turnstileEnabled } from '@/lib/turnstile';

export { turnstileEnabled };

const DEFAULT_TIMEOUT_MS = 15_000;
const TOKEN_MAX_AGE_MS = 270_000;

export type TurnstileWaitResult =
  | { kind: 'verified'; token: string }
  | { kind: 'disabled' }
  | { kind: 'timeout' }
  | { kind: 'failed'; code?: string }
  | { kind: 'cancelled' };

export interface UseTurnstileWaiterOptions {
  timeoutMs?: number;
  onVerified?: () => void;
}

type WidgetStatus = 'loading' | 'ready' | 'verified' | 'expired' | 'failed';

/**
 * Coordinates single-use Cloudflare Turnstile tokens with async verification.
 * Waiters resolve cleanly on verify, error, timeout, reset, replacement, or unmount.
 */
export function useTurnstileWaiter(optionsOrTimeout: number | UseTurnstileWaiterOptions = {}) {
  const timeoutMs =
    typeof optionsOrTimeout === 'number'
      ? optionsOrTimeout
      : (optionsOrTimeout.timeoutMs ?? DEFAULT_TIMEOUT_MS);
  const onVerified = typeof optionsOrTimeout === 'number' ? undefined : optionsOrTimeout.onVerified;

  const widgetRef = useRef<TurnstileWidgetRef>(null);
  const tokenRef = useRef<string | undefined>(undefined);
  const verifiedAtRef = useRef<number>(0);
  const statusRef = useRef<WidgetStatus>('loading');
  const lastErrorCodeRef = useRef<string | undefined>(undefined);
  const onVerifiedRef = useRef(onVerified);
  useEffect(() => {
    onVerifiedRef.current = onVerified;
  });

  const activeWaitRef = useRef<{
    settle: (result: TurnstileWaitResult) => void;
    timerId: number | null;
  } | null>(null);

  const cancelPendingWaiter = useCallback(() => {
    const pending = activeWaitRef.current;
    if (!pending) return;
    activeWaitRef.current = null;
    if (pending.timerId !== null) {
      window.clearTimeout(pending.timerId);
    }
    pending.settle({ kind: 'cancelled' });
  }, []);

  useEffect(() => cancelPendingWaiter, [cancelPendingWaiter]);

  const hasFreshToken = useCallback(() => {
    if (!tokenRef.current) return false;
    return Date.now() - verifiedAtRef.current < TOKEN_MAX_AGE_MS;
  }, []);

  const consumeToken = useCallback((): string | undefined => {
    const token = tokenRef.current;
    tokenRef.current = undefined;
    verifiedAtRef.current = 0;
    statusRef.current = 'loading';
    lastErrorCodeRef.current = undefined;
    if (token) {
      try {
        widgetRef.current?.reset();
      } catch {
        // Never lose an already-obtained token if SDK reset throws.
      }
    }
    return token;
  }, []);

  const waitForToken = useCallback((): Promise<TurnstileWaitResult> => {
    if (!turnstileEnabled()) {
      cancelPendingWaiter();
      return Promise.resolve({ kind: 'disabled' });
    }

    if (hasFreshToken()) {
      cancelPendingWaiter();
      const token = consumeToken();
      if (token) {
        return Promise.resolve({ kind: 'verified', token });
      }
    }

    const hadStaleToken = Boolean(tokenRef.current);
    if (hadStaleToken) {
      tokenRef.current = undefined;
      verifiedAtRef.current = 0;
      statusRef.current = 'expired';
    }

    cancelPendingWaiter();

    const effectiveStatus = widgetRef.current?.getPhase?.() ?? statusRef.current;
    const shouldRetry =
      hadStaleToken || effectiveStatus === 'failed' || effectiveStatus === 'expired';
    if (shouldRetry) {
      statusRef.current = 'loading';
      lastErrorCodeRef.current = undefined;
    }

    return new Promise<TurnstileWaitResult>((resolve) => {
      let settled = false;
      const settle = (result: TurnstileWaitResult) => {
        if (settled) return;
        settled = true;
        resolve(result);
      };

      const timerId = window.setTimeout(() => {
        if (activeWaitRef.current?.settle === settle) {
          activeWaitRef.current = null;
        }
        // Leave an in-progress healthy widget running on timeout, but surface
        // a manual retry control in case the challenge silently stalled.
        try {
          widgetRef.current?.markSlow?.();
        } catch {
          // Ignore ref throws on unmount boundaries.
        }
        settle({ kind: 'timeout' });
      }, timeoutMs);

      activeWaitRef.current = { settle, timerId };

      if (shouldRetry) {
        try {
          widgetRef.current?.retry();
        } catch {
          if (activeWaitRef.current?.settle === settle) {
            activeWaitRef.current = null;
          }
          window.clearTimeout(timerId);
          statusRef.current = 'failed';
          settle({ kind: 'failed', code: 'retry_failed' });
        }
      }
    });
  }, [cancelPendingWaiter, consumeToken, hasFreshToken, timeoutMs]);

  const handleVerify = useCallback(
    (token: string) => {
      tokenRef.current = token;
      verifiedAtRef.current = Date.now();
      statusRef.current = 'verified';
      lastErrorCodeRef.current = undefined;
      onVerifiedRef.current?.();

      const pending = activeWaitRef.current;
      if (pending) {
        activeWaitRef.current = null;
        if (pending.timerId !== null) {
          window.clearTimeout(pending.timerId);
        }
        const consumed = consumeToken();
        if (consumed) {
          pending.settle({ kind: 'verified', token: consumed });
        } else {
          pending.settle({ kind: 'failed' });
        }
      }
    },
    [consumeToken],
  );

  const handleExpire = useCallback(() => {
    tokenRef.current = undefined;
    verifiedAtRef.current = 0;
    statusRef.current = 'expired';
    // Let Cloudflare's refresh-expired: 'auto' refresh the challenge.
  }, []);

  const handleError = useCallback((code?: string) => {
    tokenRef.current = undefined;
    verifiedAtRef.current = 0;
    statusRef.current = 'failed';
    lastErrorCodeRef.current = code;

    const pending = activeWaitRef.current;
    if (pending) {
      activeWaitRef.current = null;
      if (pending.timerId !== null) {
        window.clearTimeout(pending.timerId);
      }
      pending.settle({ kind: 'failed', code });
    }
  }, []);

  const resetWidget = useCallback(() => {
    cancelPendingWaiter();
    tokenRef.current = undefined;
    verifiedAtRef.current = 0;
    statusRef.current = 'loading';
    lastErrorCodeRef.current = undefined;
    try {
      widgetRef.current?.reset();
    } catch {
      // Ignore SDK reset errors during explicit view transitions.
    }
  }, [cancelPendingWaiter]);

  return {
    widgetRef,
    takeToken: consumeToken,
    waitForToken,
    handleVerify,
    handleExpire,
    handleError,
    resetWidget,
  };
}
