import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { useAuth } from './AuthContext';
import { PwaContext, type InstallOutcome, type PwaContextValue } from './PwaContext';
import { isNotificationStreamLive } from '@/hooks/useNotificationStream';
import {
  getNotificationCount,
  getNotifications,
  getPushConfig,
  savePushSubscription,
  sendTestPush,
} from '@/api/notifications';
import {
  APP_VERSION_INFO,
  clearDismissedUpdateBuildId,
  dismissUpdateBuildId,
  fetchLatestVersionManifest,
  getDismissedUpdateBuildId,
  isNewerRelease,
  type AppVersionInfo,
} from '@/lib/appVersion';
import {
  activateWaitingServiceWorker,
  checkForServiceWorkerUpdate,
  clearDeferredInstallPrompt,
  detectPwaPlatform,
  dismissInstallBanner,
  getDeferredInstallPrompt,
  getNotificationStatus,
  initPwaListeners,
  isInstallBannerDismissed,
  isIosPlatform,
  isPushSupported,
  isRunningStandalone,
  registerServiceWorkerOnLoad,
  reloadPageForUpdate,
  requestNotificationPermission,
  showLocalNotification,
  subscribeInstallPrompt,
  subscribeToPush,
  updateAppBadge,
  waitForActiveServiceWorker,
  type NotificationStatus,
} from '@/lib/pwa';
import { toast } from '@/lib/toast';
import { getErrorMessage } from '@/lib/utils';

const InstallAppModal = lazy(() =>
  import('@/components/pwa/InstallAppModal').then((m) => ({ default: m.InstallAppModal })),
);

const INITIAL_UPDATE_CHECK_DELAY_MS = 15_000;
const UPDATE_POLL_INTERVAL_MS = 5 * 60 * 1000;
const UPDATE_CHECK_COOLDOWN_MS = 60_000;
const CONTROLLER_RELOAD_FALLBACK_MS = 1500;

export function PwaProvider({
  children,
  enableAutoUpdateChecks = import.meta.env.PROD,
  onReload = reloadPageForUpdate,
}: {
  children: ReactNode;
  enableAutoUpdateChecks?: boolean;
  onReload?: () => void;
}) {
  const { t } = useTranslation();
  const { user, isAuthenticated } = useAuth();

  const [platform] = useState(() => detectPwaPlatform());
  const isIos = isIosPlatform(platform);
  const pushSupported = isPushSupported();

  const [isStandalone, setIsStandalone] = useState(() => isRunningStandalone());
  const [canPromptInstall, setCanPromptInstall] = useState(
    () => getDeferredInstallPrompt() !== null,
  );
  const [bannerDismissed, setBannerDismissed] = useState(() =>
    isInstallBannerDismissed(),
  );
  const [installModalOpen, setInstallModalOpen] = useState(false);
  const [notificationStatus, setNotificationStatus] = useState<NotificationStatus>(
    () => getNotificationStatus(platform, isRunningStandalone()),
  );
  const [notificationBusy, setNotificationBusy] = useState(false);
  const [swReady, setSwReady] = useState(false);
  const [pushServerEnabled, setPushServerEnabled] = useState(false);
  const [vapidPublicKey, setVapidPublicKey] = useState<string | null>(null);
  const [pushSubscribed, setPushSubscribed] = useState(false);

  const [updateAvailable, setUpdateAvailable] = useState(false);
  const [updateLatestVersion, setUpdateLatestVersion] = useState<string | null>(null);
  const [updateLatestBuildId, setUpdateLatestBuildId] = useState<string | null>(null);
  const [updateDismissed, setUpdateDismissed] = useState(false);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateApplying, setUpdateApplying] = useState(false);

  const swRegistrationRef = useRef<ServiceWorkerRegistration | null>(null);
  const reloadOnControllerChangeRef = useRef(false);
  const reloadingRef = useRef(false);
  const lastAutoCheckAtRef = useRef(0);
  const updateFallbackTimerRef = useRef<number | null>(null);
  const onReloadRef = useRef(onReload);
  useEffect(() => {
    onReloadRef.current = onReload;
  }, [onReload]);

  const triggerReload = useCallback(() => {
    if (reloadingRef.current) {
      return;
    }
    reloadingRef.current = true;
    reloadOnControllerChangeRef.current = false;
    if (updateFallbackTimerRef.current !== null) {
      window.clearTimeout(updateFallbackTimerRef.current);
      updateFallbackTimerRef.current = null;
    }
    onReloadRef.current();
  }, []);

  const markUpdateDetected = useCallback(
    (remote: AppVersionInfo | null, options?: { forceShow?: boolean }) => {
      const targetBuildId = remote?.buildId ?? 'sw-update';
      setUpdateAvailable(true);
      if (remote) {
        setUpdateLatestVersion(remote.version);
        setUpdateLatestBuildId(remote.buildId);
      }
      const dismissed =
        !options?.forceShow && getDismissedUpdateBuildId() === targetBuildId;
      setUpdateDismissed(dismissed);
    },
    [],
  );

  const syncEnvironment = useCallback(() => {
    const standalone = isRunningStandalone();
    setIsStandalone(standalone);
    setCanPromptInstall(getDeferredInstallPrompt() !== null);
    setNotificationStatus(getNotificationStatus(platform, standalone));
  }, [platform]);

  const syncPushWithKey = useCallback(
    async (serverEnabled: boolean, publicKey: string | null): Promise<boolean> => {
      if (!isAuthenticated || !serverEnabled || !publicKey) {
        setPushSubscribed(false);
        return false;
      }
      if (getNotificationStatus(platform, isRunningStandalone()) !== 'granted') {
        setPushSubscribed(false);
        return false;
      }

      const registration = await waitForActiveServiceWorker();
      if (!registration) {
        return false;
      }
      swRegistrationRef.current = registration;
      setSwReady(true);

      const payload = await subscribeToPush(registration, publicKey);
      if (!payload) {
        return false;
      }

      try {
        const res = await savePushSubscription(payload);
        setPushSubscribed(res.subscribed);
        return res.subscribed;
      } catch {
        return false;
      }
    },
    [isAuthenticated, platform],
  );

  const syncPushSubscription = useCallback(async (): Promise<boolean> => {
    if (!isAuthenticated) {
      setPushSubscribed(false);
      return false;
    }

    let enabled = pushServerEnabled;
    let key = vapidPublicKey;
    if (!enabled || !key) {
      try {
        const cfg = await getPushConfig();
        enabled = cfg.enabled;
        key = cfg.vapid_public_key;
        setPushServerEnabled(enabled);
        setVapidPublicKey(key);
      } catch {
        return false;
      }
    }

    return syncPushWithKey(enabled, key);
  }, [isAuthenticated, pushServerEnabled, syncPushWithKey, vapidPublicKey]);

  const checkForUpdate = useCallback(
    async (options?: { manual?: boolean }): Promise<boolean> => {
      const manual = Boolean(options?.manual);
      if (!manual) {
        if (typeof navigator !== 'undefined' && navigator.onLine === false) {
          return false;
        }
        const now = Date.now();
        if (now - lastAutoCheckAtRef.current < UPDATE_CHECK_COOLDOWN_MS) {
          return false;
        }
        lastAutoCheckAtRef.current = now;
      } else {
        setUpdateChecking(true);
      }

      try {
        const [remote] = await Promise.all([
          fetchLatestVersionManifest(),
          checkForServiceWorkerUpdate(swRegistrationRef.current),
        ]);

        const hasWaitingSw = Boolean(
          swRegistrationRef.current?.waiting &&
            typeof navigator !== 'undefined' &&
            navigator.serviceWorker?.controller,
        );

        if (remote && isNewerRelease(APP_VERSION_INFO, remote)) {
          markUpdateDetected(remote, { forceShow: manual });
          return true;
        }

        if (hasWaitingSw) {
          markUpdateDetected(remote, { forceShow: manual });
          return true;
        }

        if (manual) {
          if (remote === null) {
            toast.info(t('pwa.update.checkFailedToast'));
          } else {
            toast.success(
              t('pwa.update.upToDateToast', { version: APP_VERSION_INFO.version }),
            );
          }
        }
        return false;
      } finally {
        if (manual) {
          setUpdateChecking(false);
        }
      }
    },
    [markUpdateDetected, t],
  );

  const checkForUpdateRef = useRef(checkForUpdate);
  useEffect(() => {
    checkForUpdateRef.current = checkForUpdate;
  }, [checkForUpdate]);

  const applyUpdate = useCallback(async (): Promise<void> => {
    setUpdateApplying(true);
    clearDismissedUpdateBuildId();

    const registration = swRegistrationRef.current;
    if (activateWaitingServiceWorker(registration)) {
      reloadOnControllerChangeRef.current = true;
      if (updateFallbackTimerRef.current !== null) {
        window.clearTimeout(updateFallbackTimerRef.current);
      }
      updateFallbackTimerRef.current = window.setTimeout(() => {
        triggerReload();
      }, CONTROLLER_RELOAD_FALLBACK_MS);
      return;
    }

    triggerReload();
  }, [triggerReload]);

  const dismissUpdatePrompt = useCallback(() => {
    dismissUpdateBuildId(updateLatestBuildId ?? 'sw-update');
    setUpdateDismissed(true);
  }, [updateLatestBuildId]);

  useEffect(() => {
    initPwaListeners();
    syncEnvironment();

    const unsubscribePrompt = subscribeInstallPrompt(() => {
      setCanPromptInstall(getDeferredInstallPrompt() !== null);
    });

    const handleAppInstalled = () => {
      setIsStandalone(true);
      setCanPromptInstall(false);
      setInstallModalOpen(false);
      setNotificationStatus(getNotificationStatus(platform, true));
    };

    const handleVisibilityOrFocus = () => {
      if (document.visibilityState === 'visible') {
        syncEnvironment();
      }
    };

    window.addEventListener('appinstalled', handleAppInstalled);
    window.addEventListener('focus', syncEnvironment);
    document.addEventListener('visibilitychange', handleVisibilityOrFocus);

    const media =
      typeof window.matchMedia === 'function'
        ? window.matchMedia('(display-mode: standalone)')
        : null;
    const handleMediaChange = () => syncEnvironment();
    media?.addEventListener?.('change', handleMediaChange);

    let mounted = true;
    let cleanupUpdateListeners: (() => void) | null = null;
    const swContainer =
      typeof navigator !== 'undefined' && 'serviceWorker' in navigator
        ? navigator.serviceWorker
        : null;

    const notifySwUpdateFound = () => {
      if (!mounted) return;
      void fetchLatestVersionManifest().then((remote) => {
        if (!mounted) return;
        markUpdateDetected(remote);
      });
    };

    const cancelSwOnLoad = registerServiceWorkerOnLoad((registration) => {
      if (!mounted || !registration) {
        return;
      }
      swRegistrationRef.current = registration;
      setSwReady(true);

      if (registration.waiting && swContainer?.controller) {
        notifySwUpdateFound();
      }

      if (typeof registration.addEventListener === 'function') {
        let activeInstalling: ServiceWorker | null = null;
        let handleStateChange: (() => void) | null = null;

        const handleUpdateFound = () => {
          const installing = registration.installing;
          if (!installing) return;
          if (activeInstalling && handleStateChange && typeof activeInstalling.removeEventListener === 'function') {
            activeInstalling.removeEventListener('statechange', handleStateChange);
          }
          activeInstalling = installing;
          handleStateChange = () => {
            if (installing.state === 'installed' && swContainer?.controller) {
              notifySwUpdateFound();
            }
          };
          if (typeof installing.addEventListener === 'function') {
            installing.addEventListener('statechange', handleStateChange);
          }
        };

        registration.addEventListener('updatefound', handleUpdateFound);
        cleanupUpdateListeners = () => {
          if (typeof registration.removeEventListener === 'function') {
            registration.removeEventListener('updatefound', handleUpdateFound);
          }
          if (activeInstalling && handleStateChange && typeof activeInstalling.removeEventListener === 'function') {
            activeInstalling.removeEventListener('statechange', handleStateChange);
          }
        };
      }
    });

    const handleSwMessage = (event: MessageEvent) => {
      const data = event.data as { type?: string } | null;
      if (data?.type === 'PUSH_SUBSCRIPTION_CHANGED') {
        void syncPushSubscription();
      }
    };
    const handleControllerChange = () => {
      if (reloadOnControllerChangeRef.current) {
        triggerReload();
      }
    };
    swContainer?.addEventListener?.('message', handleSwMessage);
    swContainer?.addEventListener?.('controllerchange', handleControllerChange);

    return () => {
      mounted = false;
      cancelSwOnLoad();
      cleanupUpdateListeners?.();
      unsubscribePrompt();
      window.removeEventListener('appinstalled', handleAppInstalled);
      window.removeEventListener('focus', syncEnvironment);
      document.removeEventListener('visibilitychange', handleVisibilityOrFocus);
      media?.removeEventListener?.('change', handleMediaChange);
      swContainer?.removeEventListener?.('message', handleSwMessage);
      swContainer?.removeEventListener?.('controllerchange', handleControllerChange);
      if (updateFallbackTimerRef.current !== null) {
        window.clearTimeout(updateFallbackTimerRef.current);
        updateFallbackTimerRef.current = null;
      }
    };
  }, [markUpdateDetected, platform, syncEnvironment, syncPushSubscription, triggerReload]);

  useEffect(() => {
    if (!enableAutoUpdateChecks) {
      return;
    }

    const initialTimer = window.setTimeout(() => {
      void checkForUpdateRef.current({ manual: false });
    }, INITIAL_UPDATE_CHECK_DELAY_MS);

    const pollTimer = window.setInterval(() => {
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') {
        return;
      }
      void checkForUpdateRef.current({ manual: false });
    }, UPDATE_POLL_INTERVAL_MS);

    const handleWakeCheck = () => {
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') {
        return;
      }
      void checkForUpdateRef.current({ manual: false });
    };

    window.addEventListener('focus', handleWakeCheck);
    window.addEventListener('online', handleWakeCheck);
    document.addEventListener('visibilitychange', handleWakeCheck);

    return () => {
      window.clearTimeout(initialTimer);
      window.clearInterval(pollTimer);
      window.removeEventListener('focus', handleWakeCheck);
      window.removeEventListener('online', handleWakeCheck);
      document.removeEventListener('visibilitychange', handleWakeCheck);
    };
  }, [enableAutoUpdateChecks]);

  // Fetch server VAPID config & automatically sync browser PushSubscription when authenticated.
  useEffect(() => {
    if (!isAuthenticated || user?.must_change_password) {
      setPushSubscribed(false);
      updateAppBadge(0);
      return;
    }

    let cancelled = false;
    void (async () => {
      try {
        const cfg = await getPushConfig();
        if (cancelled) return;
        setPushServerEnabled(cfg.enabled);
        setVapidPublicKey(cfg.vapid_public_key);
        if (
          cfg.enabled &&
          cfg.vapid_public_key &&
          getNotificationStatus(platform, isRunningStandalone()) === 'granted'
        ) {
          await syncPushWithKey(cfg.enabled, cfg.vapid_public_key);
        }
      } catch {
        // Ignore transient config errors; card still shows permission status.
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [isAuthenticated, user?.id, user?.company_id, user?.must_change_password, platform, syncPushWithKey]);

  const openInstallModal = useCallback(() => setInstallModalOpen(true), []);
  const closeInstallModal = useCallback(() => setInstallModalOpen(false), []);

  const dismissBanner = useCallback(() => {
    dismissInstallBanner();
    setBannerDismissed(true);
  }, []);

  const triggerInstall = useCallback(async (): Promise<InstallOutcome> => {
    if (isStandalone) {
      return 'installed';
    }

    const promptEvent = getDeferredInstallPrompt();
    if (promptEvent) {
      try {
        await promptEvent.prompt();
        const choice = await promptEvent.userChoice;
        clearDeferredInstallPrompt();
        if (choice.outcome === 'accepted') {
          setInstallModalOpen(false);
          toast.success(t('pwa.installCard.installedToast'));
          return 'accepted';
        }
        return 'dismissed';
      } catch {
        clearDeferredInstallPrompt();
        setInstallModalOpen(true);
        return 'guide';
      }
    }

    setInstallModalOpen(true);
    return 'guide';
  }, [isStandalone, t]);

  const enableNotifications = useCallback(async (): Promise<NotificationStatus> => {
    const currentStatus = getNotificationStatus(platform, isStandalone);
    setNotificationStatus(currentStatus);

    if (currentStatus === 'ios-install-required') {
      setInstallModalOpen(true);
      return currentStatus;
    }
    if (currentStatus === 'insecure-context' || currentStatus === 'unsupported') {
      return currentStatus;
    }
    if (currentStatus === 'denied') {
      toast.warning(t('pwa.notifications.blockedToast'));
      return currentStatus;
    }

    setNotificationBusy(true);
    try {
      // Request permission immediately so iOS Safari keeps the user gesture intact.
      const permission = await requestNotificationPermission();
      const nextStatus = getNotificationStatus(platform, isStandalone);
      setNotificationStatus(nextStatus);

      if (permission === 'granted') {
        const registration = await waitForActiveServiceWorker();
        if (registration) {
          swRegistrationRef.current = registration;
          setSwReady(true);
        }
        await syncPushSubscription();
        toast.success(t('pwa.notifications.enabledToast'));
        await showLocalNotification(t('pwa.notifications.welcomeTitle'), {
          body: t('pwa.notifications.welcomeBody'),
          tag: 'payrollmy-enabled',
          url: window.location.pathname.startsWith('/portal') ? '/portal/notifications' : '/',
        });
      } else if (permission === 'denied') {
        toast.warning(t('pwa.notifications.blockedToast'));
      }

      return nextStatus;
    } finally {
      setNotificationBusy(false);
    }
  }, [isStandalone, platform, syncPushSubscription, t]);

  const sendTestNotification = useCallback(async (): Promise<boolean> => {
    if (isAuthenticated && pushServerEnabled) {
      const synced = pushSubscribed || (await syncPushSubscription());
      if (synced) {
        try {
          const result = await sendTestPush();
          if (result.sent > 0) {
            toast.success(t('pwa.notifications.testSentToast'));
            return true;
          }
          toast.warning(t('pwa.notifications.testZeroSentToast'));
          return false;
        } catch (err) {
          toast.error(getErrorMessage(err, t('pwa.notifications.testFailedToast')));
          return false;
        }
      }
    }

    const sent = await showLocalNotification(t('pwa.notifications.testTitle'), {
      body: t('pwa.notifications.testBody'),
      tag: 'payrollmy-test',
      url: window.location.pathname.startsWith('/portal') ? '/portal/notifications' : '/',
    });
    if (sent) {
      toast.success(t('pwa.notifications.testSentToast'));
    } else {
      toast.error(t('pwa.notifications.testFailedToast'));
    }
    return sent;
  }, [isAuthenticated, pushServerEnabled, pushSubscribed, syncPushSubscription, t]);

  const canShowInstallGuide =
    !isStandalone && (canPromptInstall || isIos || platform === 'android');

  const value = useMemo<PwaContextValue>(
    () => ({
      platform,
      isIos,
      isStandalone,
      canPromptInstall,
      canShowInstallGuide,
      bannerDismissed,
      installModalOpen,
      notificationStatus,
      notificationBusy,
      swReady,
      pushSupported,
      pushServerEnabled,
      pushSubscribed,
      appVersion: APP_VERSION_INFO.version,
      appRevision: APP_VERSION_INFO.revision,
      appBuildId: APP_VERSION_INFO.buildId,
      updateAvailable,
      updateLatestVersion,
      updateLatestBuildId,
      updateDismissed,
      updateChecking,
      updateApplying,
      openInstallModal,
      closeInstallModal,
      dismissBanner,
      triggerInstall,
      enableNotifications,
      sendTestNotification,
      syncPushSubscription,
      checkForUpdate,
      applyUpdate,
      dismissUpdatePrompt,
    }),
    [
      platform,
      isIos,
      isStandalone,
      canPromptInstall,
      canShowInstallGuide,
      bannerDismissed,
      installModalOpen,
      notificationStatus,
      notificationBusy,
      swReady,
      pushSupported,
      pushServerEnabled,
      pushSubscribed,
      updateAvailable,
      updateLatestVersion,
      updateLatestBuildId,
      updateDismissed,
      updateChecking,
      updateApplying,
      openInstallModal,
      closeInstallModal,
      dismissBanner,
      triggerInstall,
      enableNotifications,
      sendTestNotification,
      syncPushSubscription,
      checkForUpdate,
      applyUpdate,
      dismissUpdatePrompt,
    ],
  );

  return (
    <PwaContext.Provider value={value}>
      <NotificationBadgeSync
        enabled={isAuthenticated && Boolean(user?.company_id) && !user?.must_change_password}
        notificationStatus={notificationStatus}
        pushSubscribed={pushSubscribed}
      />
      {children}
      {installModalOpen && (
        <Suspense fallback={null}>
          <InstallAppModal />
        </Suspense>
      )}
    </PwaContext.Provider>
  );
}

/** Leaf subscriber so 60s unread count polls never re-render PwaProvider consumers. */
function NotificationBadgeSync({
  enabled,
  notificationStatus,
  pushSubscribed,
}: {
  enabled: boolean;
  notificationStatus: NotificationStatus;
  pushSubscribed: boolean;
}) {
  const prevUnreadRef = useRef<number | null>(null);

  const { data: notifCount } = useQuery({
    queryKey: ['notification-count'],
    queryFn: getNotificationCount,
    staleTime: 25_000,
    refetchInterval: () => (isNotificationStreamLive() ? 300_000 : 60_000),
    refetchIntervalInBackground: false,
    enabled,
  });

  useEffect(() => {
    if (!enabled) {
      prevUnreadRef.current = null;
      return;
    }
    if (!notifCount) return;

    const unread = notifCount.unread;
    updateAppBadge(unread);

    const prev = prevUnreadRef.current;
    prevUnreadRef.current = unread;
    if (
      prev !== null &&
      unread > prev &&
      notificationStatus === 'granted' &&
      !pushSubscribed
    ) {
      void getNotifications(true, 1)
        .then((items) => {
          const latest = items[0];
          if (latest) {
            return showLocalNotification(latest.title, {
              body: latest.message,
              tag: `notif-${latest.id}`,
              url: window.location.pathname.startsWith('/portal') ? '/portal/notifications' : '/notifications',
            });
          }
          return false;
        })
        .catch(() => undefined);
    }
  }, [enabled, notifCount, notificationStatus, pushSubscribed]);

  return null;
}
