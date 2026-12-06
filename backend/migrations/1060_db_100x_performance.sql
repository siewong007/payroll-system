-- Forward migration 1060: Materialized audit filter fields + triggers,
-- pg_trgm search indexes, archived-row partial indexes, and dashboard payroll partial index.
-- Version 1060 sits above 1059. Do not reuse or modify deployed migrations.

-- 1. Materialize employee target UUID & privileged-role involvement on audit_logs
-- so scoped reads avoid regex + JSONB TOAST decompression on every query.
ALTER TABLE public.audit_logs
    ADD COLUMN IF NOT EXISTS target_employee_id uuid,
    ADD COLUMN IF NOT EXISTS involves_privileged_roles boolean NOT NULL DEFAULT false;

UPDATE public.audit_logs
SET
    target_employee_id = COALESCE(
        target_employee_id,
        CASE
            WHEN entity_type = 'employee' THEN entity_id
            WHEN (new_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (new_values->>'employee_id')::uuid
            WHEN (old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN (old_values->>'employee_id')::uuid
            ELSE NULL
        END
    ),
    involves_privileged_roles = (
        involves_privileged_roles
        OR (
            entity_type = 'user' AND (
                (old_values->'roles') ?| ARRAY['admin', 'super_admin']
                OR (new_values->'roles') ?| ARRAY['admin', 'super_admin']
            )
        )
    )
WHERE target_employee_id IS NULL
  AND (
      (entity_type = 'employee' AND entity_id IS NOT NULL)
      OR (new_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
      OR (old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
      OR (
          entity_type = 'user' AND (
              (old_values->'roles') ?| ARRAY['admin', 'super_admin']
              OR (new_values->'roles') ?| ARRAY['admin', 'super_admin']
          )
      )
  );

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
        ELSIF NEW.old_values IS NOT NULL AND (NEW.old_values->>'employee_id') ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' THEN
            NEW.target_employee_id := (NEW.old_values->>'employee_id')::uuid;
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

CREATE TRIGGER trg_audit_logs_materialize_fields
    BEFORE INSERT ON public.audit_logs
    FOR EACH ROW EXECUTE FUNCTION public.populate_audit_log_materialized_fields();

-- 2. Audit log keyset cursor & trigram search indexes + archived partial indexes.
CREATE INDEX IF NOT EXISTS idx_audit_logs_company_created_id
    ON public.audit_logs (company_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS idx_audit_logs_created_id
    ON public.audit_logs (created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS idx_audit_logs_description_trgm
    ON public.audit_logs USING gin (description public.gin_trgm_ops);

CREATE INDEX IF NOT EXISTS idx_audit_logs_ip_trgm
    ON public.audit_logs USING gin (ip_address public.gin_trgm_ops);

CREATE INDEX IF NOT EXISTS idx_employees_archived_id
    ON public.employees (id)
    WHERE (archived_at IS NOT NULL);

CREATE INDEX IF NOT EXISTS idx_users_archived_id
    ON public.users (id)
    WHERE (archived_at IS NOT NULL);

-- 3. Dashboard committed payroll scan index.
CREATE INDEX IF NOT EXISTS idx_payroll_runs_company_approved_paid
    ON public.payroll_runs (company_id, period_year DESC, period_month DESC)
    WHERE (status = ANY (ARRAY['approved'::public.payroll_status, 'paid'::public.payroll_status]));
