import { createContext, useContext } from 'react';
import { APP_VERSION_INFO } from '@/lib/appVersion';
import type { NotificationStatus, PwaPlatform } from '@/lib/pwa';

export type InstallOutcome = 'accepted' | 'dismissed' | 'guide' | 'installed';

export interface PwaContextValue {
  platform: PwaPlatform;
  isIos: boolean;
  isStandalone: boolean;
  canPromptInstall: boolean;
  canShowInstallGuide: boolean;
  bannerDismissed: boolean;
  installModalOpen: boolean;
  notificationStatus: NotificationStatus;
  notificationBusy: boolean;
  swReady: boolean;
  pushSupported: boolean;
  pushServerEnabled: boolean;
  pushSubscribed: boolean;
  appVersion: string;
  appRevision: string;
  appBuildId: string;
  updateAvailable: boolean;
  updateLatestVersion: string | null;
  updateLatestBuildId: string | null;
  updateDismissed: boolean;
  updateChecking: boolean;
  updateApplying: boolean;
  openInstallModal: () => void;
  closeInstallModal: () => void;
  dismissBanner: () => void;
  triggerInstall: () => Promise<InstallOutcome>;
  enableNotifications: () => Promise<NotificationStatus>;
  sendTestNotification: () => Promise<boolean>;
  syncPushSubscription: () => Promise<boolean>;
  checkForUpdate: (options?: { manual?: boolean }) => Promise<boolean>;
  applyUpdate: () => Promise<void>;
  dismissUpdatePrompt: () => void;
}

const noopAsyncInstall = async (): Promise<InstallOutcome> => 'guide';
const noopAsyncNotify = async (): Promise<NotificationStatus> => 'unsupported';
const noopAsyncBool = async (): Promise<boolean> => false;
const noopAsyncVoid = async (): Promise<void> => undefined;

const fallbackContext: PwaContextValue = {
  platform: 'desktop',
  isIos: false,
  isStandalone: false,
  canPromptInstall: false,
  canShowInstallGuide: false,
  bannerDismissed: true,
  installModalOpen: false,
  notificationStatus: 'unsupported',
  notificationBusy: false,
  swReady: false,
  pushSupported: false,
  pushServerEnabled: false,
  pushSubscribed: false,
  appVersion: APP_VERSION_INFO.version,
  appRevision: APP_VERSION_INFO.revision,
  appBuildId: APP_VERSION_INFO.buildId,
  updateAvailable: false,
  updateLatestVersion: null,
  updateLatestBuildId: null,
  updateDismissed: false,
  updateChecking: false,
  updateApplying: false,
  openInstallModal: () => undefined,
  closeInstallModal: () => undefined,
  dismissBanner: () => undefined,
  triggerInstall: noopAsyncInstall,
  enableNotifications: noopAsyncNotify,
  sendTestNotification: noopAsyncBool,
  syncPushSubscription: noopAsyncBool,
  checkForUpdate: noopAsyncBool,
  applyUpdate: noopAsyncVoid,
  dismissUpdatePrompt: () => undefined,
};

export const PwaContext = createContext<PwaContextValue>(fallbackContext);

export function usePwa(): PwaContextValue {
  return useContext(PwaContext);
}
