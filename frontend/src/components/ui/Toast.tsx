import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { AlertCircle, AlertTriangle, CheckCircle2, Info, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  ToastContext,
  allocateToastId,
  subscribeImperativeToast,
  type PushToastInput,
  type ToastContextValue,
  type ToastItem,
  type ToastTone,
} from '@/lib/toast';

const TONE_META: Record<
  ToastTone,
  { icon: typeof CheckCircle2; iconClass: string; ringClass: string; barClass: string }
> = {
  success: {
    icon: CheckCircle2,
    iconClass: 'text-emerald-600 dark:text-emerald-400',
    ringClass: 'border-emerald-200 dark:border-emerald-500/30',
    barClass: 'bg-emerald-500/60',
  },
  error: {
    icon: AlertCircle,
    iconClass: 'text-red-600 dark:text-red-400',
    ringClass: 'border-red-200 dark:border-red-500/30',
    barClass: 'bg-red-500/60',
  },
  warning: {
    icon: AlertTriangle,
    iconClass: 'text-amber-600 dark:text-amber-400',
    ringClass: 'border-amber-200 dark:border-amber-500/30',
    barClass: 'bg-amber-500/60',
  },
  info: {
    icon: Info,
    iconClass: 'text-[var(--accent-1)]',
    ringClass: 'border-[var(--border)]',
    barClass: 'bg-[var(--accent-1)]/60',
  },
};

function ToastCard({
  item,
  onDismiss,
}: {
  item: ToastItem;
  onDismiss: (id: string) => void;
}) {
  const { t } = useTranslation();
  const [paused, setPaused] = useState(false);
  const [dragOffsetX, setDragOffsetX] = useState(0);
  const touchStartX = useRef<number | null>(null);
  const meta = TONE_META[item.tone];
  const Icon = meta.icon;
  const durationMs = item.durationMs ?? 4200;

  useEffect(() => {
    if (durationMs <= 0 || paused) return;
    const timer = window.setTimeout(() => onDismiss(item.id), durationMs);
    return () => window.clearTimeout(timer);
  }, [durationMs, item.id, onDismiss, paused]);

  const handleTouchStart = (e: React.TouchEvent<HTMLDivElement>) => {
    touchStartX.current = e.touches[0]?.clientX ?? null;
    setPaused(true);
  };

  const handleTouchMove = (e: React.TouchEvent<HTMLDivElement>) => {
    if (touchStartX.current === null) return;
    const currentX = e.touches[0]?.clientX ?? touchStartX.current;
    setDragOffsetX(currentX - touchStartX.current);
  };

  const handleTouchEnd = () => {
    if (touchStartX.current !== null && Math.abs(dragOffsetX) >= 72) {
      onDismiss(item.id);
    } else {
      setDragOffsetX(0);
    }
    touchStartX.current = null;
    setPaused(false);
  };

  const dragStyle =
    dragOffsetX !== 0
      ? {
          transform: `translateX(${dragOffsetX}px)`,
          opacity: Math.max(0.25, 1 - Math.abs(dragOffsetX) / 140),
        }
      : undefined;

  return (
    <div
      role={item.tone === 'error' ? 'alert' : 'status'}
      aria-live={item.tone === 'error' ? 'assertive' : 'polite'}
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
      onFocus={() => setPaused(true)}
      onBlur={() => setPaused(false)}
      onTouchStart={handleTouchStart}
      onTouchMove={handleTouchMove}
      onTouchEnd={handleTouchEnd}
      style={dragStyle}
      className={`animate-slide-up-sm sm:animate-drop-in pointer-events-auto relative overflow-hidden flex w-full max-w-sm items-start gap-2.5 rounded-lg border bg-[var(--card)] px-3.5 py-2.5 shadow-md transition-opacity ${meta.ringClass}`}
    >
      <Icon className={`mt-0.5 h-4 w-4 shrink-0 ${meta.iconClass}`} aria-hidden="true" />
      <div className="min-w-0 flex-1 text-[13px]">
        {item.title && <p className="font-semibold text-[var(--foreground)]">{item.title}</p>}
        <p className={`break-words text-[var(--foreground)] ${item.title ? 'mt-0.5 text-xs text-[var(--muted-foreground)]' : 'font-medium'}`}>
          {item.message}
        </p>
        {item.action && (
          <button
            type="button"
            onClick={() => {
              item.action!.onClick();
              onDismiss(item.id);
            }}
            className="mt-1.5 inline-flex min-h-8 sm:min-h-6 items-center rounded px-2 py-0.5 text-xs font-semibold text-[var(--accent-1)] bg-[var(--accent-soft)] hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)]"
          >
            {item.action.label}
          </button>
        )}
      </div>
      <button
        type="button"
        onClick={() => onDismiss(item.id)}
        aria-label={t('ux.toast.dismiss')}
        className="min-h-11 min-w-11 sm:min-h-7 sm:min-w-7 -mr-1.5 -my-1.5 inline-flex items-center justify-center rounded-md p-1 text-[var(--muted-foreground)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--foreground)]"
      >
        <X className="h-4 w-4" aria-hidden="true" />
      </button>
      {durationMs > 0 && (
        <div
          aria-hidden="true"
          className={`absolute inset-x-0 bottom-0 h-0.5 origin-left animate-toast-countdown ${meta.barClass}`}
          style={{
            animationDuration: `${durationMs}ms`,
            animationPlayState: paused ? 'paused' : 'running',
          }}
        />
      )}
    </div>
  );
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [items, setItems] = useState<ToastItem[]>([]);

  const dismiss = useCallback((id: string) => {
    setItems((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const push = useCallback((input: PushToastInput) => {
    const id = allocateToastId();
    const next: ToastItem = {
      id,
      tone: input.tone ?? 'info',
      title: input.title,
      message: input.message,
      durationMs: input.durationMs ?? (input.tone === 'error' ? 6000 : 4200),
      action: input.action,
    };
    setItems((prev) => [...prev.slice(-4), next]);
    return id;
  }, []);

  useEffect(() => {
    return subscribeImperativeToast((item) => {
      setItems((prev) => [...prev.slice(-4), item]);
    });
  }, []);

  const value = useMemo<ToastContextValue>(
    () => ({
      push,
      dismiss,
      success: (message, title) => push({ tone: 'success', message, title }),
      error: (message, title) => push({ tone: 'error', message, title }),
      warning: (message, title) => push({ tone: 'warning', message, title }),
      info: (message, title) => push({ tone: 'info', message, title }),
    }),
    [dismiss, push],
  );

  return (
    <ToastContext.Provider value={value}>
      {children}
      <section
        aria-label={t('ux.toast.regionLabel')}
        className="pointer-events-none fixed inset-x-4 bottom-[calc(4.75rem+env(safe-area-inset-bottom))] z-[80] flex flex-col items-center gap-2 sm:inset-x-auto sm:right-4 sm:top-4 sm:bottom-auto sm:w-full sm:max-w-sm sm:items-end"
      >
        {items.map((item) => (
          <ToastCard key={item.id} item={item} onDismiss={dismiss} />
        ))}
      </section>
    </ToastContext.Provider>
  );
}
