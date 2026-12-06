import { useEffect, useRef } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { getAccessToken, onAuthRefreshed, refreshSessionToken } from '@/api/client';
import type { Notification, NotificationCount } from '@/api/notifications';
import { formatNotification } from '@/lib/notifications';
import { toast } from '@/lib/toast';

function resolveStreamUrl(): string {
  const raw = import.meta.env.VITE_API_URL as string | undefined;
  if (!raw) return '/api/notifications/stream';
  const normalized = raw.replace(/\/+$/, '');
  const base = normalized.endsWith('/api') ? normalized : `${normalized}/api`;
  return `${base}/notifications/stream`;
}

let activeLiveStreams = 0;

export function isNotificationStreamLive(): boolean {
  return activeLiveStreams > 0;
}

interface UseNotificationStreamOptions {
  enabled: boolean;
  userId?: string | null;
  companyId?: string | null;
}

/**
 * Authenticated Server-Sent Events subscription to `/api/notifications/stream`.
 *
 * Uses `fetch()` + `Authorization: Bearer` header rather than `EventSource` so JWTs
 * are never placed in query parameters. Degrades safely in non-streaming / test
 * environments and reconnects with exponential backoff on transient drops.
 */
export function useNotificationStream({
  enabled,
  userId,
  companyId,
}: UseNotificationStreamOptions): void {
  const queryClient = useQueryClient();
  const { t } = useTranslation();
  const tRef = useRef(t);

  useEffect(() => {
    tRef.current = t;
  }, [t]);

  useEffect(() => {
    const token = getAccessToken();
    if (
      !enabled ||
      !token ||
      typeof fetch !== 'function' ||
      typeof ReadableStream === 'undefined' ||
      typeof TextDecoder === 'undefined'
    ) {
      return;
    }

    let cancelled = false;
    let attempt = 0;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let hiddenPauseTimer: ReturnType<typeof setTimeout> | null = null;
    let pausedByHidden = false;
    let authRefreshAttempted = false;
    let activeController: AbortController | null = null;
    let isCurrentLive = false;

    const clearHiddenTimer = () => {
      if (hiddenPauseTimer !== null) {
        clearTimeout(hiddenPauseTimer);
        hiddenPauseTimer = null;
      }
    };

    const setLive = (next: boolean) => {
      if (next === isCurrentLive) return;
      isCurrentLive = next;
      activeLiveStreams = Math.max(0, activeLiveStreams + (next ? 1 : -1));
    };

    const scheduleReconnect = () => {
      setLive(false);
      if (cancelled || pausedByHidden) return;
      const delay = Math.min(30_000, 2_000 * 2 ** Math.min(attempt, 4));
      attempt += 1;
      timer = setTimeout(() => {
        timer = null;
        void connect();
      }, delay);
    };

    const handleFrame = (eventName: string, dataText: string) => {
      if (eventName === 'connected') {
        try {
          const parsed = JSON.parse(dataText) as NotificationCount;
          if (typeof parsed?.unread === 'number' && typeof parsed?.total === 'number') {
            queryClient.setQueryData(['notification-count'], parsed);
          }
        } catch {
          queryClient.invalidateQueries({ queryKey: ['notification-count'] });
        }
        return;
      }

      if (eventName === 'unread_changed') {
        queryClient.invalidateQueries({ queryKey: ['notification-count'] });
        queryClient.invalidateQueries({ queryKey: ['notifications'] });
        queryClient.invalidateQueries({ queryKey: ['notifications-popover'] });
        return;
      }

      if (eventName === 'notification') {
        queryClient.invalidateQueries({ queryKey: ['notification-count'] });
        queryClient.invalidateQueries({ queryKey: ['notifications'] });
        queryClient.invalidateQueries({ queryKey: ['notifications-popover'] });
        try {
          const item = JSON.parse(dataText) as Notification;
          const formatted = formatNotification(item, tRef.current);
          toast.info(formatted.message, formatted.title);
        } catch {
          // Malformed SSE data payload; queries already invalidated.
        }
      }
    };

    const connect = async () => {
      if (cancelled || pausedByHidden) return;
      const bearer = getAccessToken();
      if (!bearer) return;

      const controller = new AbortController();
      activeController = controller;

      try {
        const res = await fetch(resolveStreamUrl(), {
          method: 'GET',
          headers: {
            Authorization: `Bearer ${bearer}`,
            Accept: 'text/event-stream',
          },
          credentials: 'include',
          signal: controller.signal,
        });

        if (res.status === 401) {
          setLive(false);
          if (!authRefreshAttempted) {
            authRefreshAttempted = true;
            const refreshed = await refreshSessionToken();
            if (refreshed && !cancelled && !pausedByHidden) {
              attempt = 0;
              void connect();
            }
          }
          return;
        }
        if (res.status === 403) {
          setLive(false);
          return;
        }
        if (!res.ok || !res.body) {
          scheduleReconnect();
          return;
        }

        attempt = 0;
        authRefreshAttempted = false;
        setLive(true);
        const reader = res.body.getReader();
        const decoder = new TextDecoder('utf-8');
        let buffer = '';

        while (!cancelled) {
          const { done, value } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });

          let splitIdx = buffer.search(/\r?\n\r?\n/);
          while (splitIdx !== -1) {
            const rawFrame = buffer.slice(0, splitIdx);
            const sepMatch = buffer.slice(splitIdx).match(/^\r?\n\r?\n/);
            buffer = buffer.slice(splitIdx + (sepMatch ? sepMatch[0].length : 2));

            let eventName = 'message';
            const dataLines: string[] = [];
            for (const line of rawFrame.split(/\r?\n/)) {
              if (!line || line.startsWith(':')) continue;
              if (line.startsWith('event:')) {
                eventName = line.slice(6).trim();
              } else if (line.startsWith('data:')) {
                dataLines.push(line.slice(5).trimStart());
              }
            }
            if (dataLines.length > 0) {
              handleFrame(eventName, dataLines.join('\n'));
            }
            splitIdx = buffer.search(/\r?\n\r?\n/);
          }
        }

        if (!cancelled) {
          scheduleReconnect();
        }
      } catch {
        if (!cancelled) {
          scheduleReconnect();
        }
      }
    };

    const onVisibilityChange = () => {
      if (typeof document === 'undefined' || cancelled) return;
      if (document.visibilityState === 'hidden') {
        clearHiddenTimer();
        hiddenPauseTimer = setTimeout(() => {
          hiddenPauseTimer = null;
          if (cancelled || document.visibilityState !== 'hidden') return;
          pausedByHidden = true;
          if (timer) {
            clearTimeout(timer);
            timer = null;
          }
          setLive(false);
          activeController?.abort();
          activeController = null;
        }, 30_000);
      } else {
        clearHiddenTimer();
        if (pausedByHidden) {
          pausedByHidden = false;
          attempt = 0;
          void connect();
        }
      }
    };

    const unsubscribeAuthRefresh = onAuthRefreshed(() => {
      authRefreshAttempted = false;
      if (cancelled || pausedByHidden || isCurrentLive) return;
      if (timer) {
        clearTimeout(timer);
        timer = null;
      }
      attempt = 0;
      void connect();
    });

    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibilityChange);
    }

    void connect();

    return () => {
      cancelled = true;
      setLive(false);
      clearHiddenTimer();
      unsubscribeAuthRefresh();
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
      if (timer) clearTimeout(timer);
      activeController?.abort();
    };
  }, [enabled, userId, companyId, queryClient]);
}
