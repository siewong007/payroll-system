-- Forward migration 1064:
-- 1. Target-company serialization & monotonic lease_epoch fencing on background_jobs (INV-29 / BackgroundJobLease.tla).
-- 2. INV-09 trigger enforcement on attendance_breaks UPDATE and attendance_records check_out_at UPDATE (BreakOnlyWhileCheckedIn).
-- 3. Partial unique index preventing QR token replay across concurrent check-ins.
-- 4. Dual target-employee materialization (old_target_employee_id) on audit_logs.
-- 5. Level-2 escalate_role_snapshot on leave_requests, claims, and overtime_applications.

-- 1. Background job target_company_id + monotonic lease_epoch fencing
ALTER TABLE public.background_jobs
    ADD COLUMN IF NOT EXISTS target_company_id uuid REFERENCES public.companies(id) ON DELETE CASCADE,
    ADD COLUMN IF NOT EXISTS lease_epoch bigint NOT NULL DEFAULT 0;

DROP INDEX IF EXISTS public.background_jobs_one_active_backup_import;

CREATE UNIQUE INDEX background_jobs_one_active_backup_import
    ON public.background_jobs (COALESCE(target_company_id, company_id))
    WHERE ((job_type)::text = 'backup_import'::text)
      AND (status = ANY (ARRAY['pending'::text, 'running'::text]));

-- 2. INV-09 BreakOnlyWhileCheckedIn: enforce on INSERT OR UPDATE of attendance_breaks AND UPDATE of attendance_records.check_out_at
DROP TRIGGER IF EXISTS trg_attendance_breaks_require_open_record ON public.attendance_breaks;

CREATE TRIGGER trg_attendance_breaks_require_open_record
    BEFORE INSERT OR UPDATE ON public.attendance_breaks
    FOR EACH ROW EXECUTE FUNCTION public.enforce_attendance_break_on_open_record();

CREATE OR REPLACE FUNCTION public.enforce_attendance_record_checkout_breaks_closed()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO 'public', 'pg_temp'
AS $$
BEGIN
    IF NEW.check_out_at IS NOT NULL THEN
        IF EXISTS (
            SELECT 1
            FROM public.attendance_breaks ab
            WHERE ab.attendance_record_id = NEW.id
              AND ab.company_id = NEW.company_id
              AND (ab.ended_at IS NULL OR ab.ended_at > NEW.check_out_at)
        ) THEN
            RAISE EXCEPTION 'Cannot check out while an open or out-of-bounds break exists for this attendance record'
                USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_attendance_records_require_breaks_closed ON public.attendance_records;

CREATE TRIGGER trg_attendance_records_require_breaks_closed
    BEFORE UPDATE OF check_out_at ON public.attendance_records
    FOR EACH ROW EXECUTE FUNCTION public.enforce_attendance_record_checkout_breaks_closed();

-- 3. Deduplicate any legacy duplicate (employee_id, qr_token_id) pairs and prevent concurrent QR token replay on attendance_records
WITH ranked AS (
    SELECT id,
           ROW_NUMBER() OVER (
               PARTITION BY employee_id, qr_token_id
               ORDER BY created_at ASC, id ASC
           ) AS rn
    FROM public.attendance_records
    WHERE qr_token_id IS NOT NULL
)
UPDATE public.attendance_records ar
SET qr_token_id = NULL
FROM ranked
WHERE ar.id = ranked.id
  AND ranked.rn > 1;

CREATE UNIQUE INDEX IF NOT EXISTS attendance_records_employee_qr_token_uidx
    ON public.attendance_records (employee_id, qr_token_id)
    WHERE (qr_token_id IS NOT NULL);

-- 4. Dual target employee materialization on audit_logs (never lose archived old_values.employee_id)
ALTER TABLE public.audit_logs
    ADD COLUMN IF NOT EXISTS old_target_employee_id uuid;

UPDATE public.audit_logs
SET
    target_employee_id = COALESCE(
        target_employee_id,
        CASE
            WHEN entity_type = 'employee' THEN entity_id
            WHEN (new_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (new_values->>'employee_id')::uuid
            WHEN entity_type = 'employee_change_request' AND (new_values->>'id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (new_values->>'id')::uuid
            WHEN entity_type = 'shift_swap' AND (new_values->>'target_employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (new_values->>'target_employee_id')::uuid
            WHEN (old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (old_values->>'employee_id')::uuid
            ELSE NULL
        END
    ),
    old_target_employee_id = COALESCE(
        old_target_employee_id,
        CASE
            WHEN (old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (old_values->>'employee_id')::uuid
            WHEN entity_type = 'employee_change_request' AND (old_values->>'id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (old_values->>'id')::uuid
            WHEN entity_type = 'shift_swap' AND (new_values->>'requester_employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (new_values->>'requester_employee_id')::uuid
            ELSE NULL
        END
    )
WHERE (
    target_employee_id IS NULL
    OR old_target_employee_id IS NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_old_target_employee_id
    ON public.audit_logs (old_target_employee_id)
    WHERE (old_target_employee_id IS NOT NULL);

CREATE OR REPLACE FUNCTION public.populate_audit_log_materialized_fields()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO 'public', 'pg_temp'
AS $$
BEGIN
    IF NEW.target_employee_id IS NULL THEN
        IF NEW.entity_type = 'employee' AND NEW.entity_id IS NOT NULL THEN
            NEW.target_employee_id := NEW.entity_id;
        ELSIF NEW.new_values IS NOT NULL AND (NEW.new_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.target_employee_id := (NEW.new_values->>'employee_id')::uuid;
        ELSIF NEW.entity_type = 'employee_change_request' AND NEW.new_values IS NOT NULL AND (NEW.new_values->>'id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.target_employee_id := (NEW.new_values->>'id')::uuid;
        ELSIF NEW.entity_type = 'shift_swap' AND NEW.new_values IS NOT NULL AND (NEW.new_values->>'target_employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.target_employee_id := (NEW.new_values->>'target_employee_id')::uuid;
        ELSIF NEW.old_values IS NOT NULL AND (NEW.old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.target_employee_id := (NEW.old_values->>'employee_id')::uuid;
        END IF;
    END IF;

    IF NEW.old_target_employee_id IS NULL THEN
        IF NEW.old_values IS NOT NULL AND (NEW.old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.old_target_employee_id := (NEW.old_values->>'employee_id')::uuid;
        ELSIF NEW.entity_type = 'employee_change_request' AND NEW.old_values IS NOT NULL AND (NEW.old_values->>'id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.old_target_employee_id := (NEW.old_values->>'id')::uuid;
        ELSIF NEW.entity_type = 'shift_swap' AND NEW.new_values IS NOT NULL AND (NEW.new_values->>'requester_employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.old_target_employee_id := (NEW.new_values->>'requester_employee_id')::uuid;
        END IF;
    END IF;

    IF NEW.involves_privileged_roles IS NOT TRUE AND NEW.entity_type = 'user' THEN
        IF (NEW.old_values IS NOT NULL AND (NEW.old_values->'roles') ?| ARRAY['admin', 'super_admin'])
           OR (NEW.new_values IS NOT NULL AND (NEW.new_values->'roles') ?| ARRAY['admin', 'super_admin'])
        THEN
            NEW.involves_privileged_roles := TRUE;
        END IF;
    END IF;

    RETURN NEW;
END;
$$;

-- 5. Snapshot Level-2 escalation role onto approvals at submission time
ALTER TABLE public.leave_requests
    ADD COLUMN IF NOT EXISTS escalate_role_snapshot text;

ALTER TABLE public.claims
    ADD COLUMN IF NOT EXISTS escalate_role_snapshot text;

ALTER TABLE public.overtime_applications
    ADD COLUMN IF NOT EXISTS escalate_role_snapshot text;

ALTER TABLE public.leave_requests
    ADD CONSTRAINT leave_requests_escalate_role_snapshot_check
        CHECK (escalate_role_snapshot IS NULL OR escalate_role_snapshot IN ('hr_manager', 'finance', 'admin', 'super_admin'));

ALTER TABLE public.claims
    ADD CONSTRAINT claims_escalate_role_snapshot_check
        CHECK (escalate_role_snapshot IS NULL OR escalate_role_snapshot IN ('hr_manager', 'finance', 'admin', 'super_admin'));

ALTER TABLE public.overtime_applications
    ADD CONSTRAINT overtime_applications_escalate_role_snapshot_check
        CHECK (escalate_role_snapshot IS NULL OR escalate_role_snapshot IN ('hr_manager', 'finance', 'admin', 'super_admin'));
