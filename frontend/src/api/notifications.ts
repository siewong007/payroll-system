import api from './client';

export interface Notification {
  id: string;
  user_id: string;
  company_id: string;
  notification_type: string;
  title: string;
  message: string;
  entity_type: string | null;
  entity_id: string | null;
  template_key?: string | null;
  params_json?: Record<string, unknown> | null;
  is_read: boolean;
  read_at: string | null;
  created_at: string;
}

export interface NotificationCount {
  unread: number;
  total: number;
}

export interface PushConfig {
  enabled: boolean;
  vapid_public_key: string | null;
}

export interface PushSubscriptionPayload {
  endpoint: string;
  keys: {
    p256dh: string;
    auth: string;
  };
}

export interface PushSubscriptionStatus {
  subscribed: boolean;
  active_subscriptions: number;
}

export interface TestPushResult {
  queued: number;
  sent: number;
  failed: number;
  gone: number;
}

export type NotificationCategory =
  | 'payroll'
  | 'approvals'
  | 'shifts'
  | 'attendance'
  | 'compliance'
  | 'system';

export interface NotificationPreferenceItem {
  category: NotificationCategory;
  in_app_enabled: boolean;
  push_enabled: boolean;
  email_enabled: boolean;
}

export interface PushDeviceSummary {
  id: string;
  user_agent: string | null;
  failure_count: number;
  last_seen_at: string;
  created_at: string;
}

export interface NotificationListParams {
  unread_only?: boolean;
  limit?: number;
  offset?: number;
  category?: NotificationCategory | '';
}

export function getNotifications(
  unreadOnlyOrParams: boolean | NotificationListParams = false,
  limit = 50,
) {
  const params =
    typeof unreadOnlyOrParams === 'object'
      ? {
          unread_only: unreadOnlyOrParams.unread_only ?? false,
          limit: unreadOnlyOrParams.limit ?? 50,
          offset: unreadOnlyOrParams.offset ?? 0,
          category: unreadOnlyOrParams.category || undefined,
        }
      : { unread_only: unreadOnlyOrParams, limit };
  return api.get<Notification[]>('/notifications', { params }).then((r) => r.data);
}

export const getNotificationCount = () =>
  api.get<NotificationCount>('/notifications/count').then((r) => r.data);

export const markAsRead = (id: string) =>
  api.put(`/notifications/${id}/read`).then((r) => r.data);

export const markAllRead = () =>
  api.put('/notifications/read-all').then((r) => r.data);

export const deleteNotification = (id: string) =>
  api.delete(`/notifications/${id}`).then((r) => r.data);

export const getNotificationPreferences = () =>
  api.get<NotificationPreferenceItem[]>('/notifications/preferences').then((r) => r.data);

export const updateNotificationPreferences = (preferences: NotificationPreferenceItem[]) =>
  api
    .put<NotificationPreferenceItem[]>('/notifications/preferences', { preferences })
    .then((r) => r.data);

export const getPushConfig = () =>
  api.get<PushConfig>('/notifications/push-config').then((r) => r.data);

export const listPushDevices = () =>
  api.get<PushDeviceSummary[]>('/notifications/subscriptions').then((r) => r.data);

export const revokePushDevice = (id: string) =>
  api.delete(`/notifications/subscriptions/${id}`).then((r) => r.data);

export const savePushSubscription = (payload: PushSubscriptionPayload) =>
  api.post<PushSubscriptionStatus>('/notifications/subscriptions', payload).then((r) => r.data);

export const deletePushSubscription = (endpoint: string) =>
  api
    .delete<PushSubscriptionStatus>('/notifications/subscriptions', { data: { endpoint } })
    .then((r) => r.data);

export const sendTestPush = () =>
  api.post<TestPushResult>('/notifications/test-push').then((r) => r.data);
