import { useEffect, useState } from 'react';
import { useInRouterContext, useLocation } from 'react-router';
import { useTranslation } from 'react-i18next';
import { WifiOff } from 'lucide-react';

function OfflineBannerContent({ pathname }: { pathname: string }) {
  const { t } = useTranslation();
  const [isOffline, setIsOffline] = useState(
    typeof navigator !== 'undefined' ? !navigator.onLine : false,
  );

  useEffect(() => {
    const handleOnline = () => setIsOffline(false);
    const handleOffline = () => setIsOffline(true);

    window.addEventListener('online', handleOnline);
    window.addEventListener('offline', handleOffline);
    return () => {
      window.removeEventListener('online', handleOnline);
      window.removeEventListener('offline', handleOffline);
    };
  }, []);

  // Dark standalone wall kiosks render their own dark-friendly transient status.
  if (pathname.startsWith('/kiosk')) {
    return null;
  }

  if (!isOffline) {
    return null;
  }

  return (
    <div
      role="status"
      aria-live="polite"
      className="sticky top-0 z-[70] safe-area-top flex items-center justify-center gap-2 border-b border-amber-200 bg-amber-50 px-4 pt-[max(0.375rem,env(safe-area-inset-top))] pb-1.5 text-center text-xs font-medium text-amber-900 dark:border-amber-500/30 dark:bg-amber-950/90 dark:text-amber-200"
    >
      <WifiOff className="h-4 w-4 shrink-0" aria-hidden="true" />
      <span>{t('common.offlineBanner')}</span>
    </div>
  );
}

function OfflineBannerRouterAware() {
  const { pathname } = useLocation();
  return <OfflineBannerContent pathname={pathname} />;
}

export function OfflineBanner() {
  const inRouter = useInRouterContext();
  if (inRouter) {
    return <OfflineBannerRouterAware />;
  }
  const pathname = typeof window !== 'undefined' ? window.location.pathname : '';
  return <OfflineBannerContent pathname={pathname} />;
}
