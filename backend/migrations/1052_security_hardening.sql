-- Security hardening migration:
--   1. Global WebAuthn credential_id uniqueness on passkey_credentials
--   2. Staged side-effects column for draft opening-balance batches
--   3. Durable first-device enrollment tracking on employees
--   4. Session & cookie binding columns on attendance_device_challenges
--   5. Cross-tenant composite foreign keys & enforce_immutable_company_id triggers
--   6. Push outbox cleanup when a user loses company membership
--   7. NOT NULL security booleans, financial/URL CHECKs, import job uniqueness,
--      and explicit search_path on database functions.

-- 1. Global WebAuthn credential_id uniqueness
ALTER TABLE public.passkey_credentials
    ADD COLUMN credential_id text;

UPDATE public.passkey_credentials
   SET credential_id = COALESCE(NULLIF(credential_json->'cred'->>'cred_id', ''), id::text);

ALTER TABLE public.passkey_credentials
    ALTER COLUMN credential_id SET NOT NULL;

CREATE UNIQUE INDEX passkey_credentials_credential_id_key
    ON public.passkey_credentials (credential_id);

-- 2. Staged opening-balance side-effects (tp3, cp38_directives, leave_balances)
ALTER TABLE public.employee_opening_balances
    ADD COLUMN staged_side_effects jsonb;

-- 3. Durable first-device enrollment tracking
ALTER TABLE public.employees
    ADD COLUMN attendance_device_enrolled_once boolean NOT NULL DEFAULT FALSE;

UPDATE public.employees e
   SET attendance_device_enrolled_once = TRUE
 WHERE EXISTS (
     SELECT 1 FROM public.employee_attendance_devices d
     WHERE d.employee_id = e.id
 );

-- 4. Device challenge session & cookie binding
ALTER TABLE public.attendance_device_challenges
    ADD COLUMN session_id uuid,
    ADD COLUMN cookie_device_id uuid;

-- 5. Cross-tenant composite FKs & immutable company_id triggers
ALTER TABLE ONLY public.merit_items
    ADD CONSTRAINT merit_items_id_company_key UNIQUE (id, company_id);

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_id_company_key UNIQUE (id, company_id);

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_id_company_key UNIQUE (id, company_id);

ALTER TABLE ONLY public.attendance_kiosk_credentials
    ADD CONSTRAINT attendance_kiosk_credentials_id_company_key UNIQUE (id, company_id);

DROP TRIGGER IF EXISTS merit_entries_same_company_trigger ON public.merit_entries;
CREATE TRIGGER merit_entries_same_company_trigger
    BEFORE INSERT OR UPDATE ON public.merit_entries
    FOR EACH ROW EXECUTE FUNCTION public.enforce_merit_entry_same_company();

ALTER TABLE ONLY public.merit_entries
    DROP CONSTRAINT merit_entries_employee_id_fkey,
    DROP CONSTRAINT merit_entries_item_id_fkey,
    ADD CONSTRAINT merit_entries_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE,
    ADD CONSTRAINT merit_entries_item_tenant_fkey
        FOREIGN KEY (item_id, company_id) REFERENCES public.merit_items(id, company_id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.payroll_entries
    DROP CONSTRAINT payroll_entries_leave_request_id_fkey,
    DROP CONSTRAINT payroll_entries_overtime_application_id_fkey,
    ADD CONSTRAINT payroll_entries_leave_request_tenant_fkey
        FOREIGN KEY (leave_request_id, company_id) REFERENCES public.leave_requests(id, company_id) ON DELETE SET NULL (leave_request_id),
    ADD CONSTRAINT payroll_entries_overtime_application_tenant_fkey
        FOREIGN KEY (overtime_application_id, company_id) REFERENCES public.overtime_applications(id, company_id) ON DELETE SET NULL (overtime_application_id);

ALTER TABLE ONLY public.employee_attendance_devices
    DROP CONSTRAINT employee_attendance_devices_employee_id_fkey,
    ADD CONSTRAINT employee_attendance_devices_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

ALTER TABLE ONLY public.attendance_device_challenges
    DROP CONSTRAINT attendance_device_challenges_employee_id_fkey,
    ADD CONSTRAINT attendance_device_challenges_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

ALTER TABLE ONLY public.attendance_personal_qr_tokens
    DROP CONSTRAINT attendance_personal_qr_tokens_employee_id_fkey,
    ADD CONSTRAINT attendance_personal_qr_tokens_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

ALTER TABLE ONLY public.attendance_network_observations
    DROP CONSTRAINT attendance_network_observations_employee_id_fkey,
    ADD CONSTRAINT attendance_network_observations_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

ALTER TABLE ONLY public.attendance_qr_tokens
    DROP CONSTRAINT attendance_qr_tokens_kiosk_credential_id_fkey,
    ADD CONSTRAINT attendance_qr_tokens_kiosk_credential_tenant_fkey
        FOREIGN KEY (kiosk_credential_id, company_id) REFERENCES public.attendance_kiosk_credentials(id, company_id) ON DELETE CASCADE;

CREATE TRIGGER payroll_entries_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.payroll_entries
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER employee_attendance_devices_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_attendance_devices
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER attendance_device_challenges_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.attendance_device_challenges
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER attendance_personal_qr_tokens_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.attendance_personal_qr_tokens
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER attendance_network_observations_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.attendance_network_observations
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER attendance_network_dismissals_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.attendance_network_dismissals
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER company_locations_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.company_locations
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER company_settings_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.company_settings
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER company_work_schedules_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.company_work_schedules
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER employee_work_schedules_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_work_schedules
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER holidays_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.holidays
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER notifications_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.notifications
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER working_day_config_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.working_day_config
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER audit_logs_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.audit_logs
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TRIGGER push_outbox_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.push_outbox
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

-- 6. Mark pending push_outbox rows gone when user loses company membership
CREATE OR REPLACE FUNCTION public.cleanup_user_company_dependents() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    DELETE FROM public.user_group_members ugm
     USING public.user_groups ug
     WHERE ugm.group_id = ug.id
       AND ugm.user_id = OLD.user_id
       AND ug.company_id = OLD.company_id;

    DELETE FROM public.notifications
     WHERE user_id = OLD.user_id
       AND company_id = OLD.company_id;

    UPDATE public.push_outbox
       SET status = 'gone',
           last_error = 'user removed from company'
     WHERE user_id = OLD.user_id
       AND company_id = OLD.company_id
       AND status = 'pending';

    RETURN OLD;
END
$$;

-- 7. NOT NULL security booleans, financial/URL CHECKs, import job uniqueness & function search_path
UPDATE public.users SET is_active = TRUE WHERE is_active IS NULL;
ALTER TABLE public.users ALTER COLUMN is_active SET NOT NULL;

UPDATE public.employees SET is_active = TRUE WHERE is_active IS NULL;
ALTER TABLE public.employees ALTER COLUMN is_active SET NOT NULL;

UPDATE public.companies SET is_active = TRUE WHERE is_active IS NULL;
ALTER TABLE public.companies ALTER COLUMN is_active SET NOT NULL;

UPDATE public.documents SET is_confidential = FALSE WHERE is_confidential IS NULL;
ALTER TABLE public.documents ALTER COLUMN is_confidential SET NOT NULL;

UPDATE public.payroll_entries SET is_processed = FALSE WHERE is_processed IS NULL;
ALTER TABLE public.payroll_entries ALTER COLUMN is_processed SET NOT NULL;

UPDATE public.payroll_entries SET is_taxable = TRUE WHERE is_taxable IS NULL;
ALTER TABLE public.payroll_entries ALTER COLUMN is_taxable SET NOT NULL;

UPDATE public.employee_allowances SET is_active = TRUE WHERE is_active IS NULL;
ALTER TABLE public.employee_allowances ALTER COLUMN is_active SET NOT NULL;

ALTER TABLE public.companies
    ADD CONSTRAINT companies_unpaid_leave_divisor_chk
    CHECK (unpaid_leave_divisor IS NULL OR (unpaid_leave_divisor >= 1 AND unpaid_leave_divisor <= 31));

ALTER TABLE public.payroll_items
    ADD CONSTRAINT payroll_items_non_negative_amounts_chk
    CHECK (
        basic_salary >= 0
        AND gross_salary >= 0
        AND (taxable_gross IS NULL OR taxable_gross >= 0)
        AND total_allowances >= 0
        AND total_overtime >= 0
        AND total_bonus >= 0
        AND total_commission >= 0
        AND total_claims >= 0
        AND employer_cost >= 0
    );

ALTER TABLE public.payroll_entries
    ADD CONSTRAINT payroll_entries_amount_non_negative_chk
    CHECK (amount >= 0);

ALTER TABLE public.employee_allowances
    ADD CONSTRAINT employee_allowances_amount_non_negative_chk
    CHECK (amount >= 0);

ALTER TABLE public.salary_history
    ADD CONSTRAINT salary_history_non_negative_chk
    CHECK (old_salary >= 0 AND new_salary >= 0);

ALTER TABLE public.claims
    DROP CONSTRAINT IF EXISTS claims_receipt_url_scheme_chk,
    ADD CONSTRAINT claims_receipt_url_scheme_chk
    CHECK (receipt_url IS NULL OR receipt_url = '' OR receipt_url LIKE '/api/uploads/%')
    NOT VALID;

ALTER TABLE public.leave_requests
    DROP CONSTRAINT IF EXISTS leave_requests_attachment_url_scheme_chk,
    ADD CONSTRAINT leave_requests_attachment_url_scheme_chk
    CHECK (attachment_url IS NULL OR attachment_url = '' OR attachment_url LIKE '/api/uploads/%')
    NOT VALID;

ALTER TABLE public.documents
    DROP CONSTRAINT IF EXISTS documents_file_url_scheme_chk,
    ADD CONSTRAINT documents_file_url_scheme_chk
    CHECK (file_url = '' OR file_url LIKE '/api/uploads/%' OR file_url ~* '^https://')
    NOT VALID;

ALTER TABLE public.companies
    ADD CONSTRAINT companies_logo_url_scheme_chk
    CHECK (
        logo_url IS NULL
        OR logo_url = ''
        OR (logo_url !~ '(\.\.|\\)' AND logo_url ~* '^(/api/uploads/[^/]+$|https://)')
    )
    NOT VALID;

ALTER TABLE public.push_outbox
    ADD CONSTRAINT push_outbox_url_relative_chk
    CHECK (url ~ '^/([^/\\].*)?$')
    NOT VALID;

CREATE UNIQUE INDEX background_jobs_one_active_employee_import
    ON public.background_jobs (company_id, (payload->>'session_id'))
    WHERE job_type = 'employee_import'
      AND status IN ('queued', 'running')
      AND payload->>'session_id' IS NOT NULL;

CREATE OR REPLACE FUNCTION public.assert_valid_timezone() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
    AS $$
BEGIN
    IF NEW.timezone IS NULL
       OR NOT EXISTS (SELECT 1 FROM pg_catalog.pg_timezone_names WHERE name = NEW.timezone) THEN
        RAISE EXCEPTION 'invalid IANA timezone: %', NEW.timezone USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

ALTER FUNCTION public.payroll_runs_default_period_dimensions()
    SET search_path = pg_catalog, public, pg_temp;

ALTER FUNCTION public.effective_employee_shift(uuid, date)
    SET search_path = pg_catalog, public, pg_temp;
