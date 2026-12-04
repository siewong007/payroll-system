import { useEffect, useState } from 'react';
import { useIsFetching, useIsMutating } from '@tanstack/react-query';

/**
 * Thin top progress indicator driven by active React Query requests.
 * Debounced by 180ms so instant/cache-hit navigations never flash.
 */
export function TopProgressBar() {
  const isFetching = useIsFetching();
  const isMutating = useIsMutating();
  const activeCount = isFetching + isMutating;
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (activeCount === 0) {
      setVisible(false);
      return;
    }
    const timer = window.setTimeout(() => setVisible(true), 180);
    return () => window.clearTimeout(timer);
  }, [activeCount]);

  if (!visible) return null;

  return (
    <div
      aria-hidden="true"
      className="fixed top-0 inset-x-0 z-[90] h-0.5 overflow-hidden pointer-events-none bg-transparent"
    >
      <div className="h-full w-2/5 rounded-full bg-[var(--accent-1)] animate-top-progress" />
    </div>
  );
}
