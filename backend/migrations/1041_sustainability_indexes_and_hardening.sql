-- Sustainability, query-performance, and foreign-key B-tree indexes across
-- push delivery, attendance security credentials, schedules, leave balances,
-- and checkout-anomaly scans.

-- ─── Web Push FKs & non-partial session/company lookups (1034) ───

CREATE INDEX IF NOT EXISTS idx_push_outbox_company_id
    ON public.push_outbox (company_id);

CREATE INDEX IF NOT EXISTS idx_push_outbox_user_id
    ON public.push_outbox (user_id);

CREATE INDEX IF NOT EXISTS idx_push_outbox_subscription_id
    ON public.push_outbox (subscription_id);

CREATE INDEX IF NOT EXISTS idx_push_subscriptions_session_id
    ON public.push_subscriptions (session_id);

CREATE INDEX IF NOT EXISTS idx_push_subscriptions_company_id
    ON public.push_subscriptions (company_id);

-- ─── Attendance device challenges & personal QR tokens (1040) ───

CREATE INDEX IF NOT EXISTS idx_attendance_device_challenges_company_id
    ON public.attendance_device_challenges (company_id);

CREATE INDEX IF NOT EXISTS idx_attendance_device_challenges_user_id
    ON public.attendance_device_challenges (user_id);

CREATE INDEX IF NOT EXISTS idx_attendance_device_challenges_employee_id
    ON public.attendance_device_challenges (employee_id);

CREATE INDEX IF NOT EXISTS idx_attendance_personal_qr_tokens_company_id
    ON public.attendance_personal_qr_tokens (company_id);

CREATE INDEX IF NOT EXISTS idx_attendance_personal_qr_tokens_employee_id
    ON public.attendance_personal_qr_tokens (employee_id);

CREATE INDEX IF NOT EXISTS idx_attendance_personal_qr_tokens_user_id
    ON public.attendance_personal_qr_tokens (user_id);

-- ─── Remaining unindexed tenant/employee/leave FKs ───

CREATE INDEX IF NOT EXISTS idx_attendance_network_observations_employee_id
    ON public.attendance_network_observations (employee_id);

CREATE INDEX IF NOT EXISTS idx_employee_attendance_devices_user_id
    ON public.employee_attendance_devices (user_id);

CREATE INDEX IF NOT EXISTS idx_employee_work_schedules_company_id
    ON public.employee_work_schedules (company_id);

CREATE INDEX IF NOT EXISTS idx_leave_balances_leave_type_id
    ON public.leave_balances (leave_type_id);

-- ─── Partial index for check-out forensic/cookie time scans (1040) ───

CREATE INDEX IF NOT EXISTS idx_attendance_records_company_checkout_time
    ON public.attendance_records (company_id, check_out_at DESC)
    WHERE check_out_cookie_id IS NOT NULL;
