-- Forward migration 1059: Formal invariant DB constraints/triggers,
-- attachment persistence on email_logs, hot/FK indexes, and dead-index cleanup.
-- Version 1059 sits above 1058. Do not reuse or modify deployed migrations.

-- 1. INV-26: Archived employees must always have is_active = FALSE.
UPDATE public.employees
SET is_active = FALSE
WHERE archived_at IS NOT NULL AND is_active IS TRUE;

ALTER TABLE public.employees
    ADD CONSTRAINT employees_archived_inactive_check
    CHECK (archived_at IS NULL OR is_active IS NOT TRUE);

-- 2. INV-09: Reject inserting a break onto an already checked-out attendance record.
CREATE OR REPLACE FUNCTION public.enforce_attendance_break_on_open_record()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO 'public', 'pg_temp'
AS $$
BEGIN
    IF EXISTS (
        SELECT 1
        FROM public.attendance_records ar
        WHERE ar.id = NEW.attendance_record_id
          AND ar.company_id = NEW.company_id
          AND ar.check_out_at IS NOT NULL
    ) THEN
        RAISE EXCEPTION 'Cannot start a break on a checked-out attendance record'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER trg_attendance_breaks_require_open_record
    BEFORE INSERT ON public.attendance_breaks
    FOR EACH ROW EXECUTE FUNCTION public.enforce_attendance_break_on_open_record();

-- 3. INV-30 / C1: Persist managed upload URL on email_logs for durable attachment retries.
ALTER TABLE public.email_logs
    ADD COLUMN IF NOT EXISTS attachment_upload_url text;

-- 4. INV-28: Enforce composite (holiday_id, company_id) tenant FK on holiday_exceptions.
ALTER TABLE public.holidays
    ADD CONSTRAINT holidays_id_company_key UNIQUE (id, company_id);

ALTER TABLE public.holiday_exceptions
    DROP CONSTRAINT IF EXISTS holiday_exceptions_holiday_id_fkey;

ALTER TABLE public.holiday_exceptions
    ADD CONSTRAINT holiday_exceptions_holiday_tenant_fkey
    FOREIGN KEY (holiday_id, company_id) REFERENCES public.holidays(id, company_id) ON DELETE CASCADE;

-- 5. INV-29: Prevent duplicate concurrent backup_import jobs per target company.
CREATE UNIQUE INDEX IF NOT EXISTS background_jobs_one_active_backup_import
    ON public.background_jobs (company_id)
    WHERE ((job_type)::text = 'backup_import'::text)
      AND (status = ANY (ARRAY['pending'::text, 'running'::text]));

-- 6. C5 / H3: Add verified missing FK and hot composite/partial indexes.
CREATE INDEX IF NOT EXISTS idx_push_outbox_notification_id
    ON public.push_outbox (notification_id)
    WHERE (notification_id IS NOT NULL);

CREATE INDEX IF NOT EXISTS idx_attendance_breaks_record_started
    ON public.attendance_breaks (attendance_record_id, started_at);

CREATE INDEX IF NOT EXISTS idx_employee_dated_shifts_company_date
    ON public.employee_dated_shifts (company_id, work_date);

CREATE INDEX IF NOT EXISTS idx_employee_dated_shifts_template
    ON public.employee_dated_shifts (shift_template_id)
    WHERE (shift_template_id IS NOT NULL);

CREATE INDEX IF NOT EXISTS idx_employee_work_schedules_emp_eff
    ON public.employee_work_schedules (employee_id, effective_from DESC);

CREATE INDEX IF NOT EXISTS idx_notifications_compliance_dedupe
    ON public.notifications (company_id, entity_id, notification_type, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_notifications_user_company_unread_recent
    ON public.notifications (user_id, company_id, created_at DESC, id DESC)
    WHERE (is_read = false);

CREATE INDEX IF NOT EXISTS idx_shift_swaps_company_target
    ON public.shift_swaps (company_id, target_employee_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_leave_requests_company_approved_dates
    ON public.leave_requests (company_id, start_date, end_date)
    WHERE ((status)::text = 'approved'::text);

CREATE INDEX IF NOT EXISTS idx_merit_entries_company_item
    ON public.merit_entries (company_id, item_id);

CREATE INDEX IF NOT EXISTS idx_payroll_runs_company_non_draft_dates
    ON public.payroll_runs (company_id, period_start, period_end)
    WHERE (status <> ALL (ARRAY['draft'::public.payroll_status, 'cancelled'::public.payroll_status]));

CREATE INDEX IF NOT EXISTS idx_attendance_records_company_status_checkin
    ON public.attendance_records (company_id, status, check_in_at);

-- 7. H3: Drop verified dead, exact-prefix, and low-cardinality redundant indexes.
DROP INDEX IF EXISTS public.idx_documents_search_trgm;
DROP INDEX IF EXISTS public.idx_salary_history_company;
DROP INDEX IF EXISTS public.idx_uploaded_files_company;
DROP INDEX IF EXISTS public.idx_user_notif_prefs_user_company;
DROP INDEX IF EXISTS public.idx_code_items_company_group;
DROP INDEX IF EXISTS public.idx_employees_company_email_lower;
DROP INDEX IF EXISTS public.idx_employees_payroll_active;
DROP INDEX IF EXISTS public.idx_email_logs_status;
DROP INDEX IF EXISTS public.idx_audit_logs_action;
DROP INDEX IF EXISTS public.idx_documents_expiry;
DROP INDEX IF EXISTS public.idx_overtime_approved_payroll;
DROP INDEX IF EXISTS public.idx_push_subscriptions_session_active;
DROP INDEX IF EXISTS public.idx_attendance_status;
