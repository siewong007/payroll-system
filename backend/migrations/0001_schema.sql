-- PostgreSQL 19 canonical baseline schema.
-- Generated from PostgreSQL 19 Beta 2; requires PostgreSQL 18+ for uuidv7().
-- Forward schema changes iterate above 1052 (1053_*.sql onward; versions 3, 4, 1000-1052 are retired).

DO $minimum_version$
BEGIN
    IF current_setting('server_version_num')::integer < 180000 THEN
        RAISE EXCEPTION 'PostgreSQL 18 or newer is required; PostgreSQL 19 is the canonical target';
    END IF;
END
$minimum_version$;

SET check_function_bodies = false;

-- Name: btree_gist; Type: EXTENSION; Schema: -; Owner: -
--

CREATE EXTENSION IF NOT EXISTS btree_gist WITH SCHEMA public;

--

--
-- Name: pg_trgm; Type: EXTENSION; Schema: -; Owner: -
--

CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA public;

--

--
-- Name: document_status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.document_status AS ENUM (
    'active',
    'expired',
    'archived'
);

--
-- Name: employment_type; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.employment_type AS ENUM (
    'permanent',
    'contract',
    'part_time',
    'intern',
    'daily_rated',
    'hourly_rated'
);

--
-- Name: gender_type; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.gender_type AS ENUM (
    'male',
    'female'
);

--
-- Name: marital_status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.marital_status AS ENUM (
    'single',
    'married',
    'divorced',
    'widowed'
);

--
-- Name: payroll_status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.payroll_status AS ENUM (
    'draft',
    'processing',
    'processed',
    'pending_approval',
    'approved',
    'paid',
    'cancelled'
);

--
-- Name: race_type; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.race_type AS ENUM (
    'malay',
    'chinese',
    'indian',
    'other'
);

--
-- Name: residency_status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.residency_status AS ENUM (
    'citizen',
    'permanent_resident',
    'foreigner'
);

--
-- Name: assert_valid_timezone(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.assert_valid_timezone() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
BEGIN
    IF NEW.timezone IS NULL
       OR NOT EXISTS (SELECT 1 FROM pg_catalog.pg_timezone_names WHERE name = NEW.timezone) THEN
        RAISE EXCEPTION 'invalid IANA timezone: %', NEW.timezone USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

--
-- Name: cleanup_user_company_dependents(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.cleanup_user_company_dependents() RETURNS trigger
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

--
-- Name: effective_employee_shift(uuid, date); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.effective_employee_shift(person uuid, target date) RETURNS TABLE(is_active boolean, is_day_off boolean, is_open boolean, start_time time without time zone, end_time time without time zone, grace_minutes integer, shift_template_id uuid, off_once boolean, has_date_override boolean)
    LANGUAGE sql STABLE ROWS 1
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
    SELECT c.is_active, c.is_day_off, c.is_open, c.start_time, c.end_time,
           c.grace_minutes, c.shift_template_id, c.priority = 1, c.priority < 3
    FROM (
        SELECT true AS is_active, true AS is_day_off, false AS is_open,
               time '00:00' AS start_time, time '00:00' AS end_time, 0 AS grace_minutes,
               NULL::uuid AS shift_template_id, 1 AS priority
        FROM public.employee_shift_off_days o
        WHERE o.employee_id = person AND o.work_date = target
        UNION ALL
        SELECT s.is_active, false, s.is_open, s.start_time, s.end_time, s.grace_minutes,
               s.shift_template_id, 2
        FROM public.employee_dated_shifts s
        WHERE s.employee_id = person AND s.work_date = target
        UNION ALL
        (SELECT w.is_active, w.is_day_off, w.is_open, w.start_time, w.end_time, w.grace_minutes,
                w.shift_template_id, 3
         FROM public.employee_work_schedules w
         WHERE w.employee_id = person AND w.day_of_week = EXTRACT(DOW FROM target)::smallint
           AND w.effective_from <= target
         ORDER BY w.effective_from DESC LIMIT 1)
    ) c ORDER BY c.priority LIMIT 1
$$;

--
-- Name: enforce_immutable_company_id(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_immutable_company_id() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF OLD.company_id IS DISTINCT FROM NEW.company_id THEN
        RAISE EXCEPTION 'Tenant ownership cannot be changed after creation'
            USING ERRCODE = '23514', CONSTRAINT = 'tenant_company_id_immutable_check';
    END IF;
    RETURN NEW;
END
$$;

--
-- Name: enforce_leave_balance_company(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_leave_balance_company() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM employees employee
        JOIN leave_types leave_type ON leave_type.id = NEW.leave_type_id
        WHERE employee.id = NEW.employee_id
          AND employee.company_id = leave_type.company_id
    ) THEN
        RAISE EXCEPTION 'Leave balance employee and leave type must belong to the same company'
            USING ERRCODE = '23514', CONSTRAINT = 'leave_balances_same_company_check';
    END IF;
    RETURN NEW;
END
$$;

--
-- Name: enforce_merit_entry_same_company(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_merit_entry_same_company() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM employees
        WHERE id = NEW.employee_id
          AND company_id = NEW.company_id
          AND deleted_at IS NULL
    ) THEN
        RAISE EXCEPTION 'Merit entry employee must belong to the same company'
            USING ERRCODE = '23514';
    END IF;
    IF NOT EXISTS (
        SELECT 1
        FROM merit_items
        WHERE id = NEW.item_id
          AND company_id = NEW.company_id
          AND is_active
    ) THEN
        RAISE EXCEPTION 'Merit entry item must belong to the same company and be active'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$;

--
-- Name: enforce_payroll_item_company(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_payroll_item_company() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM payroll_runs run
        JOIN employees employee ON employee.id = NEW.employee_id
        WHERE run.id = NEW.payroll_run_id
          AND run.company_id = employee.company_id
    ) THEN
        RAISE EXCEPTION 'Payroll item run and employee must belong to the same company'
            USING ERRCODE = '23514', CONSTRAINT = 'payroll_items_same_company_check';
    END IF;
    RETURN NEW;
END
$$;

--
-- Name: enforce_team_member_company(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_team_member_company() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM teams team
        JOIN employees employee ON employee.id = NEW.employee_id
        WHERE team.id = NEW.team_id
          AND team.company_id = employee.company_id
    ) THEN
        RAISE EXCEPTION 'Team and employee must belong to the same company'
            USING ERRCODE = '23514', CONSTRAINT = 'team_members_same_company_check';
    END IF;
    RETURN NEW;
END
$$;

--
-- Name: enforce_user_group_member_company(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_user_group_member_company() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM user_groups grp
        JOIN user_companies uc
          ON uc.user_id = NEW.user_id
         AND uc.company_id = grp.company_id
        WHERE grp.id = NEW.group_id
    ) THEN
        RAISE EXCEPTION 'User must belong to the group''s company'
            USING ERRCODE = '23514', CONSTRAINT = 'user_group_members_same_company_check';
    END IF;
    RETURN NEW;
END
$$;

--
-- Name: payroll_runs_default_period_dimensions(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.payroll_runs_default_period_dimensions() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path TO 'pg_catalog', 'public', 'pg_temp'
    AS $$
BEGIN
    IF NEW.tax_year IS NULL THEN
        NEW.tax_year := COALESCE(EXTRACT(YEAR FROM NEW.pay_date)::integer, NEW.period_year);
    END IF;
    IF NEW.contribution_year IS NULL THEN
        NEW.contribution_year := NEW.period_year;
    END IF;
    IF NEW.contribution_month IS NULL THEN
        NEW.contribution_month := NEW.period_month;
    END IF;
    RETURN NEW;
END;
$$;

--
-- Name: provision_company_defaults(uuid, uuid); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.provision_company_defaults(p_company_id uuid, p_actor_id uuid DEFAULT NULL::uuid) RETURNS void
    LANGUAGE plpgsql
    SET search_path TO 'public', 'pg_temp'
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM payroll_groups WHERE company_id = p_company_id
    ) THEN
        INSERT INTO payroll_groups (
            company_id, name, description, cutoff_day, payment_day, created_by, updated_by
        ) VALUES (
            p_company_id, 'Default', 'Default monthly payroll group', 25, 28,
            p_actor_id, p_actor_id
        )
        ON CONFLICT DO NOTHING;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM leave_types WHERE company_id = p_company_id
    ) THEN
        INSERT INTO leave_types (
            company_id, name, description, default_days, is_paid, is_system
        ) VALUES
            (p_company_id, 'Annual Leave', 'Paid annual leave entitlement (EA 1955 s.60E)', 14, true, true),
            (p_company_id, 'Sick Leave', 'Paid outpatient sick leave (EA 1955 s.60F)', 14, true, true),
            (p_company_id, 'Hospitalisation Leave', 'Paid hospitalisation leave (EA 1955 s.60F)', 60, true, true),
            (p_company_id, 'Compassionate Leave', 'Bereavement / compassionate leave', 3, true, true),
            (p_company_id, 'Maternity Leave', 'Paid maternity leave (EA 1955 s.37 — 98 consecutive days)', 98, true, true),
            (p_company_id, 'Paternity Leave', 'Paid paternity leave (EA 1955 s.60FA — 7 consecutive days)', 7, true, true),
            (p_company_id, 'Marriage Leave', 'Leave for own marriage', 3, true, true),
            (p_company_id, 'Unpaid Leave', 'Unpaid leave', 365, false, true)
        ON CONFLICT (company_id, name) DO NOTHING;
    END IF;

    INSERT INTO working_day_config (company_id, day_of_week, is_working_day)
    VALUES
        (p_company_id, 0, false),
        (p_company_id, 1, true),
        (p_company_id, 2, true),
        (p_company_id, 3, true),
        (p_company_id, 4, true),
        (p_company_id, 5, true),
        (p_company_id, 6, false)
    ON CONFLICT (company_id, day_of_week) DO NOTHING;

    INSERT INTO company_work_schedules (
        company_id, name, start_time, end_time, grace_minutes,
        half_day_hours, timezone, is_default
    ) VALUES (
        p_company_id, 'Default', '09:00', '18:00', 15,
        4.0, 'Asia/Kuala_Lumpur', true
    )
    ON CONFLICT (company_id) WHERE is_default = true DO NOTHING;

    INSERT INTO company_settings (
        company_id, category, key, value, label, description
    )
    SELECT p_company_id, defaults.category, defaults.key,
           defaults.value::jsonb, defaults.label, defaults.description
    FROM (VALUES
        ('payroll', 'default_pay_day', '"28"', 'Default Pay Day', 'Day of month for salary payment (within 7 days of period end per EA 1955 s.19)'),
        ('payroll', 'default_cutoff_day', '"25"', 'Default Cutoff Day', 'Day of month for payroll cutoff'),
        ('payroll', 'overtime_multiplier_normal', '"1.5"', 'OT Multiplier (Normal)', 'Overtime rate multiplier for normal working days (EA 1955 s.60A(3))'),
        ('payroll', 'overtime_multiplier_rest', '"2.0"', 'OT Multiplier (Rest Day)', 'Overtime rate multiplier for rest days (EA 1955 s.60(3))'),
        ('payroll', 'overtime_multiplier_public', '"3.0"', 'OT Multiplier (Public Holiday)', 'Overtime rate multiplier for public holidays (EA 1955 s.60D(3))'),
        ('payroll', 'working_days_per_month', '"26"', 'Working Days Per Month', 'Divisor used to derive the ORP / hourly rate for overtime (EA 1955 s.60I)'),
        ('payroll', 'rounding_method', '"nearest"', 'Rounding Method', 'Salary calculation rounding method'),
        ('payroll', 'working_hours_per_day', '"9"', 'Working Hours Per Day', 'Office hours per day including rest time'),
        ('payroll', 'rest_time_minutes', '"60"', 'Rest Time (minutes)', 'Daily rest time'),
        ('payroll', 'effective_hours_per_day', '"8"', 'Effective Hours Per Day', 'Working hours after rest time (max 45h/week per EA 1955 s.60A(1))'),
        ('statutory', 'minimum_wage_monthly', '"1700"', 'Statutory Minimum Wage (RM)', 'Monthly minimum wage floor under Minimum Wages Order 2024 (P.U. (A) 376/2024)'),
        ('statutory', 'epf_employer_rate_below_60', '"13"', 'EPF Employer Rate (< 60)', 'Reference Part A employer rate percentage (<= RM5,000; 12% above RM5,000)'),
        ('statutory', 'epf_employer_rate_above_60', '"4"', 'EPF Employer Rate (>= 60 Citizen)', 'Reference Part E employer rate percentage for Malaysian citizens aged 60-74'),
        ('statutory', 'epf_foreign_worker_rate', '"2"', 'EPF Foreign Worker Rate (%)', 'Reference Part F rate (2% employee + 2% employer) under EPF Amendment Act 2025'),
        ('statutory', 'socso_enabled', 'true', 'SOCSO Enabled', 'Whether SOCSO (Act 4, RM6,000 ceiling) calculations are enabled'),
        ('statutory', 'eis_enabled', 'true', 'EIS Enabled', 'Whether EIS (Act 800, RM6,000 ceiling) calculations are enabled'),
        ('statutory', 'hrdf_enabled', 'false', 'HRDF Enabled', 'Whether HRD Corp levy (Act 612) tracking is enabled'),
        ('statutory', 'hrdf_rate', '"1"', 'HRDF Rate (%)', 'HRD Corp levy percentage (1% mandatory >=10 Malaysian employees; 0.5% optional 5-9)'),
        ('system', 'currency', '"MYR"', 'Currency', 'System currency code'),
        ('system', 'date_format', '"DD/MM/YYYY"', 'Date Format', 'Display date format'),
        ('system', 'financial_year_start_month', '"1"', 'Financial Year Start', 'Financial year start month'),
        ('system', 'payslip_template', '"default"', 'Payslip Template', 'Payslip template key'),
        ('notifications', 'email_payslip', 'true', 'Email Payslips', 'Email payslips after payroll approval'),
        ('notifications', 'expiry_alert_days', '"30"', 'Document Expiry Alert (days)', 'Document expiry warning window'),
        ('notifications', 'probation_alert_days', '"14"', 'Probation End Alert (days)', 'Probation warning window'),
        ('email', 'auto_welcome_email', 'true', 'Auto Welcome Email', 'Email an employee after account creation')
    ) AS defaults(category, key, value, label, description)
    ON CONFLICT (company_id, category, key) DO NOTHING;
END
$$;

--
-- Name: attendance_device_challenges; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_device_challenges (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    user_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    nonce character varying(64) NOT NULL,
    purpose character varying(30) NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    session_id uuid,
    cookie_device_id uuid,
    CONSTRAINT attendance_device_challenges_purpose_check CHECK (((purpose)::text = ANY (ARRAY[('check_in'::character varying)::text, ('check_out'::character varying)::text, ('personal_qr'::character varying)::text])))
);

--
-- Name: attendance_kiosk_credentials; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_kiosk_credentials (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    label character varying(100) NOT NULL,
    token_hash character varying(128) NOT NULL,
    token_prefix character varying(12) NOT NULL,
    created_by uuid NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    last_used_at timestamp with time zone,
    last_used_ip text,
    revoked_at timestamp with time zone
);

--
-- Name: attendance_network_dismissals; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_network_dismissals (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    network text NOT NULL,
    prefix_len smallint NOT NULL,
    dismissed_by uuid,
    dismissed_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone DEFAULT (now() + '180 days'::interval) NOT NULL
);

--
-- Name: attendance_network_observations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_network_observations (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    network text NOT NULL,
    prefix_len smallint NOT NULL,
    observation_count integer DEFAULT 1 NOT NULL,
    anchored_count integer DEFAULT 0 NOT NULL,
    first_seen_at timestamp with time zone DEFAULT now() NOT NULL,
    last_seen_at timestamp with time zone DEFAULT now() NOT NULL,
    denied_count integer DEFAULT 0 NOT NULL,
    CONSTRAINT attendance_network_observations_counts_check CHECK (((observation_count >= 0) AND (anchored_count >= 0) AND (denied_count >= 0) AND (anchored_count <= observation_count)))
);

--
-- Name: attendance_personal_qr_tokens; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_personal_qr_tokens (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    user_id uuid NOT NULL,
    token_hash character varying(64) NOT NULL,
    action character varying(20) NOT NULL,
    device_id uuid,
    cookie_device_id uuid,
    session_id uuid,
    passkey_id uuid,
    user_agent character varying(500),
    used boolean DEFAULT false NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT attendance_personal_qr_tokens_action_check CHECK (((action)::text = ANY (ARRAY[('check_in'::character varying)::text, ('check_out'::character varying)::text])))
);

--
-- Name: attendance_qr_token_claims; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_qr_token_claims (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    token_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    claimed_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    consumed_at timestamp with time zone
);

--
-- Name: attendance_qr_tokens; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_qr_tokens (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    token character varying(128) NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    used boolean DEFAULT false NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    kiosk_credential_id uuid
);

--
-- Name: attendance_records; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attendance_records (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    check_in_at timestamp with time zone DEFAULT now() NOT NULL,
    check_out_at timestamp with time zone,
    method character varying(20) NOT NULL,
    status character varying(20) DEFAULT 'present'::character varying NOT NULL,
    latitude double precision,
    longitude double precision,
    checkout_latitude double precision,
    checkout_longitude double precision,
    notes text,
    qr_token_id uuid,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    hours_worked numeric(5,2),
    overtime_hours numeric(5,2) DEFAULT 0,
    is_outside_geofence boolean DEFAULT false,
    is_offsite_network boolean,
    check_in_session_id uuid,
    check_out_session_id uuid,
    check_in_device_id uuid,
    check_out_device_id uuid,
    check_in_cookie_id uuid,
    check_out_cookie_id uuid,
    check_in_passkey_id uuid,
    check_in_user_agent character varying(500),
    check_out_user_agent character varying(500),
    is_untrusted_device boolean,
    anomaly_flags text[] DEFAULT '{}'::text[] NOT NULL,
    check_in_photo_url text,
    check_out_photo_url text,
    check_in_photo_purged_at timestamp with time zone,
    check_out_photo_purged_at timestamp with time zone,
    CONSTRAINT attendance_records_check_in_photo_url_no_traversal CHECK (((check_in_photo_url IS NULL) OR ((check_in_photo_url ~ '^/api/uploads/[A-Za-z0-9._-]+$'::text) AND (check_in_photo_url !~ '\.\.'::text)))),
    CONSTRAINT attendance_records_check_out_photo_url_no_traversal CHECK (((check_out_photo_url IS NULL) OR ((check_out_photo_url ~ '^/api/uploads/[A-Za-z0-9._-]+$'::text) AND (check_out_photo_url !~ '\.\.'::text)))),
    CONSTRAINT attendance_records_checkin_coordinates_check CHECK ((((latitude IS NULL) = (longitude IS NULL)) AND ((latitude IS NULL) OR ((latitude >= ('-90'::integer)::double precision) AND (latitude <= (90)::double precision) AND (longitude >= ('-180'::integer)::double precision) AND (longitude <= (180)::double precision))))),
    CONSTRAINT attendance_records_checkout_coordinates_check CHECK ((((checkout_latitude IS NULL) = (checkout_longitude IS NULL)) AND ((checkout_latitude IS NULL) OR ((checkout_latitude >= ('-90'::integer)::double precision) AND (checkout_latitude <= (90)::double precision) AND (checkout_longitude >= ('-180'::integer)::double precision) AND (checkout_longitude <= (180)::double precision))))),
    CONSTRAINT attendance_records_checkout_order_check CHECK (((check_out_at IS NULL) OR (check_out_at >= check_in_at))),
    CONSTRAINT attendance_records_hours_check CHECK ((((hours_worked IS NULL) OR (hours_worked >= (0)::numeric)) AND ((overtime_hours IS NULL) OR (overtime_hours >= (0)::numeric)))),
    CONSTRAINT attendance_records_method_check CHECK (((method)::text = ANY (ARRAY[('qr_code'::character varying)::text, ('face_id'::character varying)::text, ('qr_and_face_id'::character varying)::text, ('kiosk_photo'::character varying)::text, ('manual'::character varying)::text]))),
    CONSTRAINT attendance_records_overtime_within_hours_check CHECK (((overtime_hours IS NULL) OR (hours_worked IS NULL) OR (overtime_hours <= hours_worked))),
    CONSTRAINT attendance_records_status_check CHECK (((status)::text = ANY (ARRAY[('present'::character varying)::text, ('late'::character varying)::text, ('absent'::character varying)::text, ('half_day'::character varying)::text])))
);

--
-- Name: audit_logs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.audit_logs (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid,
    action character varying(50) NOT NULL,
    entity_type character varying(50) NOT NULL,
    entity_id uuid,
    old_values jsonb,
    new_values jsonb,
    ip_address character varying(45),
    user_agent character varying(500),
    description character varying(500),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    company_id uuid
);

--
-- Name: background_jobs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.background_jobs (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    job_type character varying(50) NOT NULL,
    status text DEFAULT 'pending'::text NOT NULL,
    payload jsonb NOT NULL,
    progress_done integer DEFAULT 0 NOT NULL,
    progress_total integer DEFAULT 0 NOT NULL,
    result jsonb,
    error text,
    created_by uuid NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    started_at timestamp with time zone,
    finished_at timestamp with time zone,
    CONSTRAINT background_jobs_progress_check CHECK (((progress_done >= 0) AND (progress_total >= 0) AND ((progress_total = 0) OR (progress_done <= progress_total)))),
    CONSTRAINT background_jobs_status_check CHECK ((status = ANY (ARRAY['pending'::text, 'running'::text, 'succeeded'::text, 'failed'::text])))
);

--
-- Name: bulk_import_sessions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.bulk_import_sessions (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    user_id uuid NOT NULL,
    file_name text NOT NULL,
    row_count integer NOT NULL,
    valid_count integer NOT NULL,
    validated_data jsonb NOT NULL,
    status text DEFAULT 'pending'::text NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    confirmed_at timestamp with time zone,
    expires_at timestamp with time zone DEFAULT (now() + '01:00:00'::interval) NOT NULL,
    CONSTRAINT bulk_import_sessions_counts_check CHECK (((row_count >= 0) AND (valid_count >= 0) AND (valid_count <= row_count))),
    CONSTRAINT bulk_import_sessions_expiry_check CHECK ((expires_at > created_at)),
    CONSTRAINT bulk_import_sessions_status_check CHECK ((status = ANY (ARRAY['pending'::text, 'confirmed'::text, 'expired'::text, 'failed'::text])))
);

--
-- Name: claims; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.claims (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    company_id uuid NOT NULL,
    title character varying(255) NOT NULL,
    description text,
    amount bigint NOT NULL,
    category character varying(100),
    receipt_url character varying(500),
    receipt_file_name character varying(255),
    expense_date date NOT NULL,
    status character varying(20) DEFAULT 'draft'::character varying NOT NULL,
    submitted_at timestamp with time zone,
    reviewed_by uuid,
    reviewed_at timestamp with time zone,
    review_notes text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    payroll_run_id uuid,
    created_by uuid,
    updated_by uuid,
    editor_ids uuid[] DEFAULT '{}'::uuid[] NOT NULL,
    CONSTRAINT claims_amount_positive_check CHECK ((amount > 0)),
    CONSTRAINT claims_receipt_url_no_traversal CHECK ((((receipt_url)::text !~~ '/api/uploads/%'::text) OR ((SUBSTRING(receipt_url FROM 14) ~ '^[^/\\]+$'::text) AND (SUBSTRING(receipt_url FROM 14) !~ '\.\.'::text)))),
    CONSTRAINT claims_status_check CHECK (((status)::text = ANY (ARRAY[('draft'::character varying)::text, ('pending'::character varying)::text, ('approved'::character varying)::text, ('rejected'::character varying)::text, ('processed'::character varying)::text, ('cancelled'::character varying)::text])))
);

--
-- Name: companies; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.companies (
    id uuid DEFAULT uuidv7() NOT NULL,
    name character varying(255) NOT NULL,
    registration_number character varying(50),
    tax_number character varying(50),
    epf_number character varying(50),
    socso_code character varying(50),
    eis_code character varying(50),
    hrdf_number character varying(50),
    address_line1 character varying(255),
    address_line2 character varying(255),
    city character varying(100),
    state character varying(50),
    postcode character varying(10),
    country character varying(50) DEFAULT 'Malaysia'::character varying,
    phone character varying(20),
    email character varying(255),
    logo_url character varying(500),
    hrdf_enabled boolean DEFAULT false,
    unpaid_leave_divisor integer,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    attendance_method character varying(20) DEFAULT NULL::character varying,
    timezone character varying(50) DEFAULT 'Asia/Kuala_Lumpur'::character varying NOT NULL,
    geofence_mode character varying(10) DEFAULT 'none'::character varying NOT NULL,
    attendance_network_mode character varying(20) DEFAULT 'none'::character varying NOT NULL,
    auto_absent_last_run_date date,
    attendance_device_mode character varying(20) DEFAULT 'none'::character varying NOT NULL,
    attendance_device_auto_approve_first boolean DEFAULT true NOT NULL,
    attendance_photo_mode character varying(20) DEFAULT 'none'::character varying NOT NULL,
    attendance_photo_retention_days integer DEFAULT 30 NOT NULL,
    CONSTRAINT companies_attendance_device_mode_check CHECK (((attendance_device_mode)::text = ANY (ARRAY[('none'::character varying)::text, ('warn'::character varying)::text, ('enforce'::character varying)::text]))),
    CONSTRAINT companies_attendance_method_check CHECK (((attendance_method)::text = ANY (ARRAY[('qr_code'::character varying)::text, ('face_id'::character varying)::text, ('qr_and_face_id'::character varying)::text]))),
    CONSTRAINT companies_attendance_network_mode_check CHECK (((attendance_network_mode)::text = ANY (ARRAY[('none'::character varying)::text, ('learn'::character varying)::text, ('warn'::character varying)::text, ('enforce'::character varying)::text]))),
    CONSTRAINT companies_attendance_photo_mode_check CHECK (((attendance_photo_mode)::text = ANY (ARRAY[('none'::character varying)::text, ('optional'::character varying)::text, ('required'::character varying)::text]))),
    CONSTRAINT companies_attendance_photo_retention_days_check CHECK (((attendance_photo_retention_days >= 7) AND (attendance_photo_retention_days <= 90))),
    CONSTRAINT companies_geofence_mode_check CHECK (((geofence_mode)::text = ANY (ARRAY[('none'::character varying)::text, ('warn'::character varying)::text, ('enforce'::character varying)::text]))),
    CONSTRAINT companies_unpaid_leave_divisor_check CHECK ((unpaid_leave_divisor > 0)),
    CONSTRAINT companies_unpaid_leave_divisor_chk CHECK (((unpaid_leave_divisor IS NULL) OR ((unpaid_leave_divisor >= 1) AND (unpaid_leave_divisor <= 31))))
);

--
-- Name: company_locations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.company_locations (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(150) NOT NULL,
    latitude double precision NOT NULL,
    longitude double precision NOT NULL,
    radius_meters integer DEFAULT 200 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT company_locations_coordinates_check CHECK (((latitude >= ('-90'::integer)::double precision) AND (latitude <= (90)::double precision) AND ((longitude >= ('-180'::integer)::double precision) AND (longitude <= (180)::double precision)))),
    CONSTRAINT company_locations_radius_check CHECK ((radius_meters > 0))
);

--
-- Name: company_networks; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.company_networks (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    label character varying(150) NOT NULL,
    network text NOT NULL,
    prefix_len smallint NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    approved_by uuid,
    approved_at timestamp with time zone DEFAULT now() NOT NULL,
    learned_from_observation boolean DEFAULT false NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT company_networks_prefix_len_check CHECK (((prefix_len >= 16) AND (prefix_len <= 128)))
);

--
-- Name: company_settings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.company_settings (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    category character varying(50) NOT NULL,
    key character varying(100) NOT NULL,
    value jsonb NOT NULL,
    label character varying(255),
    description character varying(500),
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_by uuid
);

--
-- Name: company_work_schedules; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.company_work_schedules (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) DEFAULT 'Default'::character varying NOT NULL,
    start_time time without time zone DEFAULT '09:00:00'::time without time zone NOT NULL,
    end_time time without time zone DEFAULT '18:00:00'::time without time zone NOT NULL,
    grace_minutes integer DEFAULT 15 NOT NULL,
    half_day_hours numeric(4,2) DEFAULT 4.0 NOT NULL,
    timezone character varying(50) DEFAULT 'Asia/Kuala_Lumpur'::character varying NOT NULL,
    is_default boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    unpaid_break_minutes integer DEFAULT 60 NOT NULL,
    CONSTRAINT company_work_schedules_unpaid_break_check CHECK (((unpaid_break_minutes >= 0) AND (unpaid_break_minutes <= 480)))
);

--
-- Name: document_categories; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.document_categories (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) NOT NULL,
    description character varying(500),
    is_active boolean DEFAULT true,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: documents; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.documents (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid,
    category_id uuid,
    title character varying(255) NOT NULL,
    description character varying(1000),
    file_name character varying(255) NOT NULL,
    file_url character varying(1000) NOT NULL,
    file_size bigint,
    mime_type character varying(100),
    status public.document_status DEFAULT 'active'::public.document_status NOT NULL,
    issue_date date,
    expiry_date date,
    is_confidential boolean DEFAULT false NOT NULL,
    tags character varying(500),
    deleted_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT documents_file_url_no_traversal CHECK ((((file_url)::text !~~ '/api/uploads/%'::text) OR ((SUBSTRING(file_url FROM 14) ~ '^[^/\\]+$'::text) AND (SUBSTRING(file_url FROM 14) !~ '\.\.'::text))))
);

--
-- Name: eis_rates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.eis_rates (
    id uuid DEFAULT uuidv7() NOT NULL,
    wage_from bigint NOT NULL,
    wage_to bigint NOT NULL,
    employee_contribution bigint NOT NULL,
    employer_contribution bigint NOT NULL,
    effective_from date NOT NULL,
    effective_to date,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    rule_set_id uuid,
    CONSTRAINT eis_rates_contributions_check CHECK (((employee_contribution >= 0) AND (employer_contribution >= 0))),
    CONSTRAINT eis_rates_effective_dates_check CHECK (((effective_to IS NULL) OR (effective_to >= effective_from))),
    CONSTRAINT eis_rates_range_check CHECK (((wage_from >= 0) AND (wage_to >= wage_from)))
);

--
-- Name: email_logs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.email_logs (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid,
    template_id uuid,
    letter_type character varying(50) NOT NULL,
    recipient_email character varying(500) NOT NULL,
    recipient_name character varying(500),
    subject character varying(500) NOT NULL,
    body_html text NOT NULL,
    status character varying(20) DEFAULT 'pending'::character varying NOT NULL,
    error_message text,
    sent_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    attempts integer DEFAULT 0 NOT NULL,
    max_attempts integer DEFAULT 3 NOT NULL,
    next_retry_at timestamp with time zone
);

--
-- Name: email_templates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.email_templates (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) NOT NULL,
    letter_type character varying(50) NOT NULL,
    subject character varying(500) NOT NULL,
    body_html text NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

--
-- Name: employee_allowances; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_allowances (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    category character varying(20) NOT NULL,
    name character varying(100) NOT NULL,
    description character varying(255),
    amount bigint NOT NULL,
    is_taxable boolean DEFAULT true,
    is_recurring boolean DEFAULT true,
    effective_from date NOT NULL,
    effective_to date,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    company_id uuid NOT NULL,
    CONSTRAINT employee_allowances_amount_non_negative_chk CHECK ((amount >= 0)),
    CONSTRAINT employee_allowances_category_check CHECK (((category)::text = ANY (ARRAY[('earning'::character varying)::text, ('deduction'::character varying)::text])))
);

--
-- Name: employee_attendance_devices; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_attendance_devices (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    user_id uuid NOT NULL,
    public_key_raw text NOT NULL,
    public_key_fingerprint character varying(64) NOT NULL,
    device_label character varying(150) NOT NULL,
    user_agent character varying(500),
    cookie_device_id uuid,
    status character varying(20) DEFAULT 'pending'::character varying NOT NULL,
    approved_by uuid,
    approved_at timestamp with time zone,
    revoked_by uuid,
    revoked_at timestamp with time zone,
    revoke_reason character varying(400),
    last_used_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    key_algorithm text DEFAULT 'ES256'::text NOT NULL,
    CONSTRAINT employee_attendance_devices_key_algorithm_check CHECK ((key_algorithm = 'ES256'::text)),
    CONSTRAINT employee_attendance_devices_status_check CHECK (((status)::text = ANY (ARRAY[('pending'::character varying)::text, ('approved'::character varying)::text, ('revoked'::character varying)::text])))
);

--
-- Name: employee_cp38_directives; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_cp38_directives (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL,
    directive_reference text NOT NULL,
    monthly_amount bigint NOT NULL,
    start_month integer NOT NULL,
    end_month integer NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    notes text,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT employee_cp38_directives_check CHECK (((end_month >= 1) AND (end_month <= 12) AND (end_month >= start_month))),
    CONSTRAINT employee_cp38_directives_directive_reference_check CHECK ((btrim(directive_reference) <> ''::text)),
    CONSTRAINT employee_cp38_directives_monthly_amount_check CHECK ((monthly_amount > 0)),
    CONSTRAINT employee_cp38_directives_start_month_check CHECK (((start_month >= 1) AND (start_month <= 12))),
    CONSTRAINT employee_cp38_directives_tax_year_check CHECK (((tax_year >= 2000) AND (tax_year <= 2200)))
);

--
-- Name: employee_dated_shifts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_dated_shifts (
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    work_date date NOT NULL,
    is_active boolean NOT NULL,
    is_open boolean NOT NULL,
    start_time time without time zone NOT NULL,
    end_time time without time zone NOT NULL,
    grace_minutes integer NOT NULL,
    shift_template_id uuid,
    created_by uuid,
    CONSTRAINT employee_dated_shifts_check CHECK (((NOT is_open) OR is_active)),
    CONSTRAINT employee_dated_shifts_check1 CHECK (((NOT is_active) OR is_open OR (start_time <> end_time))),
    CONSTRAINT employee_dated_shifts_grace_minutes_check CHECK (((grace_minutes >= 0) AND (grace_minutes <= 120)))
);

--
-- Name: employee_opening_balances; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_opening_balances (
    id uuid DEFAULT uuidv7() NOT NULL,
    batch_id uuid NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL,
    as_of_month integer NOT NULL,
    months_worked integer DEFAULT 0 NOT NULL,
    basic_ytd bigint DEFAULT 0 NOT NULL,
    allowances_ytd bigint DEFAULT 0 NOT NULL,
    bonus_ytd bigint DEFAULT 0 NOT NULL,
    commission_ytd bigint DEFAULT 0 NOT NULL,
    overtime_ytd bigint DEFAULT 0 NOT NULL,
    unpaid_leave_ytd bigint DEFAULT 0 NOT NULL,
    non_taxable_ytd bigint DEFAULT 0 NOT NULL,
    gross_ytd bigint DEFAULT 0 NOT NULL,
    taxable_gross_ytd bigint DEFAULT 0 NOT NULL,
    epf_employee_ytd bigint DEFAULT 0 NOT NULL,
    epf_employer_ytd bigint DEFAULT 0 NOT NULL,
    socso_employee_ytd bigint DEFAULT 0 NOT NULL,
    socso_employer_ytd bigint DEFAULT 0 NOT NULL,
    eis_employee_ytd bigint DEFAULT 0 NOT NULL,
    eis_employer_ytd bigint DEFAULT 0 NOT NULL,
    lindung_24h_employee_ytd bigint DEFAULT 0 NOT NULL,
    pcb_ytd bigint DEFAULT 0 NOT NULL,
    cp38_ytd bigint DEFAULT 0 NOT NULL,
    zakat_ytd bigint DEFAULT 0 NOT NULL,
    net_ytd bigint DEFAULT 0 NOT NULL,
    tp1_relief_ytd bigint DEFAULT 0 NOT NULL,
    source_reference text,
    raw_source_json jsonb DEFAULT '{}'::jsonb NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    staged_side_effects jsonb,
    CONSTRAINT employee_opening_balances_allowances_ytd_check CHECK ((allowances_ytd >= 0)),
    CONSTRAINT employee_opening_balances_as_of_month_check CHECK (((as_of_month >= 1) AND (as_of_month <= 11))),
    CONSTRAINT employee_opening_balances_basic_ytd_check CHECK ((basic_ytd >= 0)),
    CONSTRAINT employee_opening_balances_bonus_ytd_check CHECK ((bonus_ytd >= 0)),
    CONSTRAINT employee_opening_balances_commission_ytd_check CHECK ((commission_ytd >= 0)),
    CONSTRAINT employee_opening_balances_cp38_ytd_check CHECK ((cp38_ytd >= 0)),
    CONSTRAINT employee_opening_balances_eis_employee_ytd_check CHECK ((eis_employee_ytd >= 0)),
    CONSTRAINT employee_opening_balances_eis_employer_ytd_check CHECK ((eis_employer_ytd >= 0)),
    CONSTRAINT employee_opening_balances_epf_employee_ytd_check CHECK ((epf_employee_ytd >= 0)),
    CONSTRAINT employee_opening_balances_epf_employer_ytd_check CHECK ((epf_employer_ytd >= 0)),
    CONSTRAINT employee_opening_balances_gross_ytd_check CHECK ((gross_ytd >= 0)),
    CONSTRAINT employee_opening_balances_lindung_24h_employee_ytd_check CHECK ((lindung_24h_employee_ytd >= 0)),
    CONSTRAINT employee_opening_balances_months_worked_check CHECK (((months_worked >= 0) AND (months_worked <= 11))),
    CONSTRAINT employee_opening_balances_net_ytd_check CHECK ((net_ytd >= 0)),
    CONSTRAINT employee_opening_balances_non_taxable_ytd_check CHECK ((non_taxable_ytd >= 0)),
    CONSTRAINT employee_opening_balances_overtime_ytd_check CHECK ((overtime_ytd >= 0)),
    CONSTRAINT employee_opening_balances_pcb_ytd_check CHECK ((pcb_ytd >= 0)),
    CONSTRAINT employee_opening_balances_socso_employee_ytd_check CHECK ((socso_employee_ytd >= 0)),
    CONSTRAINT employee_opening_balances_socso_employer_ytd_check CHECK ((socso_employer_ytd >= 0)),
    CONSTRAINT employee_opening_balances_tax_year_check CHECK (((tax_year >= 2000) AND (tax_year <= 2200))),
    CONSTRAINT employee_opening_balances_taxable_gross_ytd_check CHECK ((taxable_gross_ytd >= 0)),
    CONSTRAINT employee_opening_balances_tp1_relief_ytd_check CHECK ((tp1_relief_ytd >= 0)),
    CONSTRAINT employee_opening_balances_unpaid_leave_ytd_check CHECK ((unpaid_leave_ytd >= 0)),
    CONSTRAINT employee_opening_balances_zakat_ytd_check CHECK ((zakat_ytd >= 0))
);

--
-- Name: employee_shift_off_days; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_shift_off_days (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    work_date date NOT NULL,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: employee_tp1_claims; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_tp1_claims (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL,
    claim_month integer NOT NULL,
    relief_code character varying(64) NOT NULL,
    amount_sen bigint NOT NULL,
    description text,
    source_reference text,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT employee_tp1_claims_amount_sen_check CHECK ((amount_sen >= 0)),
    CONSTRAINT employee_tp1_claims_claim_month_check CHECK (((claim_month >= 1) AND (claim_month <= 12))),
    CONSTRAINT employee_tp1_claims_relief_code_check CHECK ((btrim((relief_code)::text) <> ''::text)),
    CONSTRAINT employee_tp1_claims_tax_year_check CHECK (((tax_year >= 2000) AND (tax_year <= 2200)))
);

--
-- Name: employee_work_schedules; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employee_work_schedules (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    company_id uuid NOT NULL,
    day_of_week smallint NOT NULL,
    start_time time without time zone DEFAULT '09:00:00'::time without time zone NOT NULL,
    end_time time without time zone DEFAULT '18:00:00'::time without time zone NOT NULL,
    grace_minutes integer DEFAULT 15 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    effective_from date DEFAULT '1970-01-01'::date NOT NULL,
    is_day_off boolean DEFAULT false NOT NULL,
    shift_template_id uuid,
    created_by uuid,
    is_open boolean DEFAULT false NOT NULL,
    CONSTRAINT employee_work_schedules_day_of_week_check CHECK (((day_of_week >= 0) AND (day_of_week <= 6))),
    CONSTRAINT employee_work_schedules_open_check CHECK (((NOT is_open) OR (is_active AND (NOT is_day_off))))
);

--
-- Name: employees; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.employees (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_number character varying(50) NOT NULL,
    full_name character varying(255) NOT NULL,
    ic_number character varying(20),
    passport_number character varying(50),
    date_of_birth date,
    gender public.gender_type,
    nationality character varying(50) DEFAULT 'Malaysian'::character varying,
    race public.race_type,
    residency_status public.residency_status DEFAULT 'citizen'::public.residency_status NOT NULL,
    marital_status public.marital_status DEFAULT 'single'::public.marital_status,
    email character varying(255),
    phone character varying(20),
    address_line1 character varying(255),
    address_line2 character varying(255),
    city character varying(100),
    state character varying(50),
    postcode character varying(10),
    department character varying(100),
    designation character varying(100),
    cost_centre character varying(50),
    branch character varying(100),
    employment_type public.employment_type DEFAULT 'permanent'::public.employment_type NOT NULL,
    date_joined date NOT NULL,
    probation_start date,
    probation_end date,
    confirmation_date date,
    date_resigned date,
    resignation_reason character varying(500),
    basic_salary bigint DEFAULT 0 NOT NULL,
    hourly_rate bigint,
    daily_rate bigint,
    bank_name character varying(100),
    bank_account_number character varying(50),
    bank_account_type character varying(20) DEFAULT 'savings'::character varying,
    tax_identification_number character varying(50),
    epf_number character varying(50),
    socso_number character varying(50),
    eis_number character varying(50),
    working_spouse boolean DEFAULT false,
    num_children integer DEFAULT 0,
    epf_category character(1),
    is_muslim boolean DEFAULT false,
    zakat_eligible boolean DEFAULT false,
    zakat_monthly_amount bigint DEFAULT 0,
    ptptn_monthly_amount bigint DEFAULT 0,
    tabung_haji_amount bigint DEFAULT 0,
    hrdf_contribution boolean DEFAULT true,
    payroll_group_id uuid,
    salary_group character varying(50) DEFAULT 'standard'::character varying,
    is_active boolean DEFAULT true NOT NULL,
    deleted_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    lindung_24h_opted_out boolean DEFAULT false NOT NULL,
    archived_at timestamp with time zone,
    attendance_device_enrolled_once boolean DEFAULT false NOT NULL,
    CONSTRAINT employees_basic_salary_non_negative_check CHECK ((basic_salary >= 0)),
    CONSTRAINT employees_confirmation_after_joined_check CHECK (((confirmation_date IS NULL) OR (confirmation_date >= date_joined))),
    CONSTRAINT employees_daily_rate_non_negative_check CHECK (((daily_rate IS NULL) OR (daily_rate >= 0))),
    CONSTRAINT employees_date_resigned_after_joined_check CHECK (((date_resigned IS NULL) OR (date_resigned >= date_joined))),
    CONSTRAINT employees_epf_category_check CHECK (((epf_category IS NULL) OR (epf_category = ANY (ARRAY['A'::bpchar, 'B'::bpchar, 'C'::bpchar, 'D'::bpchar, 'E'::bpchar, 'F'::bpchar])))),
    CONSTRAINT employees_hourly_rate_non_negative_check CHECK (((hourly_rate IS NULL) OR (hourly_rate >= 0))),
    CONSTRAINT employees_lindung_24h_foreigner_check CHECK ((NOT ((residency_status = 'foreigner'::public.residency_status) AND (lindung_24h_opted_out = true)))),
    CONSTRAINT employees_num_children_range_check CHECK (((num_children IS NULL) OR ((num_children >= 0) AND (num_children <= 30)))),
    CONSTRAINT employees_probation_dates_order_check CHECK (((probation_start IS NULL) OR (probation_end IS NULL) OR (probation_end >= probation_start))),
    CONSTRAINT employees_ptptn_non_negative_check CHECK (((ptptn_monthly_amount IS NULL) OR (ptptn_monthly_amount >= 0))),
    CONSTRAINT employees_tabung_haji_non_negative_check CHECK (((tabung_haji_amount IS NULL) OR (tabung_haji_amount >= 0))),
    CONSTRAINT employees_zakat_non_negative_check CHECK (((zakat_monthly_amount IS NULL) OR (zakat_monthly_amount >= 0)))
);

--
-- Name: epf_rates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.epf_rates (
    id uuid DEFAULT uuidv7() NOT NULL,
    wage_from bigint NOT NULL,
    wage_to bigint NOT NULL,
    employee_contribution bigint NOT NULL,
    employer_contribution bigint NOT NULL,
    category character(1) DEFAULT 'A'::bpchar NOT NULL,
    effective_from date NOT NULL,
    effective_to date,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    rule_set_id uuid,
    CONSTRAINT epf_rates_contributions_check CHECK (((employee_contribution >= 0) AND (employer_contribution >= 0))),
    CONSTRAINT epf_rates_effective_dates_check CHECK (((effective_to IS NULL) OR (effective_to >= effective_from))),
    CONSTRAINT epf_rates_range_check CHECK (((wage_from >= 0) AND (wage_to >= wage_from)))
);

--
-- Name: holidays; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.holidays (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(255) NOT NULL,
    date date NOT NULL,
    holiday_type character varying(50) DEFAULT 'public_holiday'::character varying NOT NULL,
    description text,
    is_recurring boolean DEFAULT false NOT NULL,
    state character varying(100),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT holidays_holiday_type_check CHECK (((holiday_type)::text = ANY (ARRAY[('public_holiday'::character varying)::text, ('company_holiday'::character varying)::text, ('replacement_leave'::character varying)::text, ('state_holiday'::character varying)::text])))
);

--
-- Name: leave_balances; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.leave_balances (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    leave_type_id uuid NOT NULL,
    year integer NOT NULL,
    entitled_days numeric(5,1) DEFAULT 0 NOT NULL,
    taken_days numeric(5,1) DEFAULT 0 NOT NULL,
    pending_days numeric(5,1) DEFAULT 0 NOT NULL,
    carried_forward numeric(5,1) DEFAULT 0 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT leave_balances_non_negative_check CHECK (((entitled_days >= (0)::numeric) AND (taken_days >= (0)::numeric) AND (pending_days >= (0)::numeric) AND (carried_forward >= (0)::numeric)))
);

--
-- Name: leave_requests; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.leave_requests (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    company_id uuid NOT NULL,
    leave_type_id uuid NOT NULL,
    start_date date NOT NULL,
    end_date date NOT NULL,
    days numeric(5,1) NOT NULL,
    reason text,
    status character varying(20) DEFAULT 'pending'::character varying NOT NULL,
    reviewed_by uuid,
    reviewed_at timestamp with time zone,
    review_notes text,
    attachment_url character varying(500),
    attachment_name character varying(255),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    editor_ids uuid[] DEFAULT '{}'::uuid[] NOT NULL,
    CONSTRAINT leave_requests_attachment_url_no_traversal CHECK ((((attachment_url)::text !~~ '/api/uploads/%'::text) OR ((SUBSTRING(attachment_url FROM 14) ~ '^[^/\\]+$'::text) AND (SUBSTRING(attachment_url FROM 14) !~ '\.\.'::text)))),
    CONSTRAINT leave_requests_dates_check CHECK ((start_date <= end_date)),
    CONSTRAINT leave_requests_days_check CHECK ((days > (0)::numeric)),
    CONSTRAINT leave_requests_status_check CHECK (((status)::text = ANY (ARRAY[('pending'::character varying)::text, ('approved'::character varying)::text, ('rejected'::character varying)::text, ('cancelled'::character varying)::text])))
);

--
-- Name: leave_types; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.leave_types (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) NOT NULL,
    description text,
    default_days numeric(5,1) DEFAULT 0 NOT NULL,
    is_paid boolean DEFAULT true NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    max_carry_forward numeric(5,1) DEFAULT 0 NOT NULL,
    carry_forward_expiry_months integer DEFAULT 3 NOT NULL,
    is_system boolean DEFAULT false NOT NULL
);

--
-- Name: lindung_24h_rates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.lindung_24h_rates (
    id uuid DEFAULT uuidv7() NOT NULL,
    rule_set_id uuid NOT NULL,
    wage_from bigint NOT NULL,
    wage_to bigint NOT NULL,
    employee_contribution bigint NOT NULL,
    effective_from date NOT NULL,
    effective_to date,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT lindung_24h_rates_dates_check CHECK (((effective_to IS NULL) OR (effective_to >= effective_from))),
    CONSTRAINT lindung_24h_rates_range_check CHECK (((wage_from >= 0) AND (wage_to >= wage_from) AND (employee_contribution >= 0)))
);

--
-- Name: merit_entries; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.merit_entries (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    item_id uuid NOT NULL,
    occurred_on date NOT NULL,
    quantity integer NOT NULL,
    points_applied integer NOT NULL,
    note character varying(500),
    recorded_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT merit_entries_points_applied_check CHECK ((points_applied <> 0)),
    CONSTRAINT merit_entries_quantity_check CHECK (((quantity >= 1) AND (quantity <= 1440)))
);

--
-- Name: merit_items; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.merit_items (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    department character varying(100) NOT NULL,
    polarity character varying(16) NOT NULL,
    name character varying(400) NOT NULL,
    score_mode character varying(16) NOT NULL,
    points integer NOT NULL,
    guidance character varying(300),
    template_key character varying(80),
    sort_order integer DEFAULT 0 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT merit_items_points_check CHECK (((((polarity)::text = 'merit'::text) AND ((score_mode)::text = 'fixed'::text) AND ((points >= 1) AND (points <= 50))) OR (((polarity)::text = 'demerit'::text) AND ((score_mode)::text = 'fixed'::text) AND ((points >= '-50'::integer) AND (points <= '-1'::integer))) OR (((polarity)::text = 'demerit'::text) AND ((score_mode)::text = 'per_minute'::text) AND ((points >= '-60'::integer) AND (points <= '-1'::integer))))),
    CONSTRAINT merit_items_polarity_check CHECK (((polarity)::text = ANY ((ARRAY['merit'::character varying, 'demerit'::character varying])::text[]))),
    CONSTRAINT merit_items_score_mode_check CHECK (((score_mode)::text = ANY ((ARRAY['fixed'::character varying, 'per_minute'::character varying])::text[])))
);

--
-- Name: mfa_challenges; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mfa_challenges (
    jti uuid NOT NULL,
    user_id uuid NOT NULL,
    attempts integer DEFAULT 0 NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    consumed_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: notifications; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notifications (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    company_id uuid NOT NULL,
    notification_type character varying(50) NOT NULL,
    title character varying(255) NOT NULL,
    message text NOT NULL,
    entity_type character varying(50),
    entity_id uuid,
    is_read boolean DEFAULT false NOT NULL,
    read_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: oauth2_accounts; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.oauth2_accounts (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    provider character varying(50) NOT NULL,
    provider_user_id character varying(255) NOT NULL,
    provider_email character varying(255),
    provider_name character varying(255),
    avatar_url text,
    access_token_hash character varying(255),
    refresh_token_hash character varying(255),
    token_expires_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: oauth2_states; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.oauth2_states (
    state character varying(255) NOT NULL,
    code_verifier character varying(128) NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: overtime_applications; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.overtime_applications (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    company_id uuid NOT NULL,
    ot_date date NOT NULL,
    start_time time without time zone NOT NULL,
    end_time time without time zone NOT NULL,
    hours numeric(5,2) NOT NULL,
    ot_type character varying(20) DEFAULT 'normal'::character varying NOT NULL,
    reason character varying(500),
    status character varying(20) DEFAULT 'pending'::character varying NOT NULL,
    reviewed_by uuid,
    reviewed_at timestamp with time zone,
    review_notes character varying(500),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    editor_ids uuid[] DEFAULT '{}'::uuid[] NOT NULL,
    payroll_run_id uuid,
    CONSTRAINT overtime_applications_hours_check CHECK (((hours > (0)::numeric) AND (hours <= (24)::numeric))),
    CONSTRAINT overtime_applications_ot_type_check CHECK (((ot_type)::text = ANY (ARRAY[('normal'::character varying)::text, ('rest_day'::character varying)::text, ('public_holiday'::character varying)::text]))),
    CONSTRAINT overtime_applications_status_check CHECK (((status)::text = ANY (ARRAY[('pending'::character varying)::text, ('approved'::character varying)::text, ('rejected'::character varying)::text, ('cancelled'::character varying)::text, ('processed'::character varying)::text])))
);

--
-- Name: passkey_challenges; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.passkey_challenges (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid,
    challenge_type character varying(20) NOT NULL,
    state_json jsonb NOT NULL,
    email character varying(255),
    expires_at timestamp with time zone DEFAULT (now() + '00:05:00'::interval) NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: passkey_credentials; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.passkey_credentials (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    credential_name character varying(255) DEFAULT 'My Passkey'::character varying NOT NULL,
    credential_json jsonb NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    last_used_at timestamp with time zone,
    credential_id text NOT NULL
);

--
-- Name: password_reset_requests; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.password_reset_requests (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    status character varying(20) DEFAULT 'pending'::character varying NOT NULL,
    requested_at timestamp with time zone DEFAULT now() NOT NULL,
    reviewed_by uuid,
    reviewed_at timestamp with time zone,
    reset_token_hash character varying(255),
    reset_token_expires_at timestamp with time zone,
    completed_at timestamp with time zone,
    CONSTRAINT password_reset_requests_status_check CHECK (((status)::text = ANY (ARRAY[('pending'::character varying)::text, ('approved'::character varying)::text, ('rejected'::character varying)::text, ('completed'::character varying)::text, ('expired'::character varying)::text])))
);

--
-- Name: payroll_entries; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.payroll_entries (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    company_id uuid NOT NULL,
    period_year integer NOT NULL,
    period_month integer NOT NULL,
    category character varying(20) NOT NULL,
    item_type character varying(50) NOT NULL,
    description character varying(255) NOT NULL,
    amount bigint NOT NULL,
    quantity numeric(10,2),
    rate bigint,
    is_taxable boolean DEFAULT true NOT NULL,
    is_processed boolean DEFAULT false NOT NULL,
    payroll_run_id uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    overtime_application_id uuid,
    leave_request_id uuid,
    editor_ids uuid[] DEFAULT '{}'::uuid[] NOT NULL,
    CONSTRAINT payroll_entries_amount_non_negative_chk CHECK ((amount >= 0)),
    CONSTRAINT payroll_entries_category_check CHECK (((category)::text = ANY (ARRAY[('earning'::character varying)::text, ('deduction'::character varying)::text])))
);

--
-- Name: payroll_groups; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.payroll_groups (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) NOT NULL,
    description character varying(255),
    cutoff_day integer DEFAULT 25 NOT NULL,
    payment_day integer DEFAULT 28 NOT NULL,
    is_active boolean DEFAULT true,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT payroll_groups_days_check CHECK (((cutoff_day >= 1) AND (cutoff_day <= 31) AND ((payment_day >= 1) AND (payment_day <= 31))))
);

--
-- Name: payroll_item_details; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.payroll_item_details (
    id uuid DEFAULT uuidv7() NOT NULL,
    payroll_item_id uuid NOT NULL,
    category character varying(20) NOT NULL,
    item_type character varying(50) NOT NULL,
    description character varying(255) NOT NULL,
    amount bigint NOT NULL,
    is_taxable boolean DEFAULT true,
    is_statutory boolean DEFAULT false,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT payroll_item_details_category_check CHECK (((category)::text = ANY (ARRAY[('earning'::character varying)::text, ('deduction'::character varying)::text])))
);

--
-- Name: payroll_items; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.payroll_items (
    id uuid DEFAULT uuidv7() NOT NULL,
    payroll_run_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    basic_salary bigint DEFAULT 0 NOT NULL,
    gross_salary bigint DEFAULT 0 NOT NULL,
    total_allowances bigint DEFAULT 0 NOT NULL,
    total_overtime bigint DEFAULT 0 NOT NULL,
    total_bonus bigint DEFAULT 0 NOT NULL,
    total_commission bigint DEFAULT 0 NOT NULL,
    total_claims bigint DEFAULT 0 NOT NULL,
    epf_employee bigint DEFAULT 0 NOT NULL,
    epf_employer bigint DEFAULT 0 NOT NULL,
    socso_employee bigint DEFAULT 0 NOT NULL,
    socso_employer bigint DEFAULT 0 NOT NULL,
    eis_employee bigint DEFAULT 0 NOT NULL,
    eis_employer bigint DEFAULT 0 NOT NULL,
    pcb_amount bigint DEFAULT 0 NOT NULL,
    zakat_amount bigint DEFAULT 0 NOT NULL,
    ptptn_amount bigint DEFAULT 0 NOT NULL,
    tabung_haji_amount bigint DEFAULT 0 NOT NULL,
    total_loan_deductions bigint DEFAULT 0 NOT NULL,
    total_other_deductions bigint DEFAULT 0 NOT NULL,
    unpaid_leave_deduction bigint DEFAULT 0 NOT NULL,
    unpaid_leave_days numeric(5,2) DEFAULT 0 NOT NULL,
    total_deductions bigint DEFAULT 0 NOT NULL,
    net_salary bigint DEFAULT 0 NOT NULL,
    employer_cost bigint DEFAULT 0 NOT NULL,
    ytd_gross bigint DEFAULT 0 NOT NULL,
    ytd_epf_employee bigint DEFAULT 0 NOT NULL,
    ytd_pcb bigint DEFAULT 0 NOT NULL,
    ytd_socso_employee bigint DEFAULT 0 NOT NULL,
    ytd_eis_employee bigint DEFAULT 0 NOT NULL,
    ytd_zakat bigint DEFAULT 0 NOT NULL,
    ytd_net bigint DEFAULT 0 NOT NULL,
    working_days integer,
    days_worked numeric(5,2),
    is_prorated boolean DEFAULT false,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    taxable_gross bigint,
    bank_name character varying(100),
    bank_account_number character varying(50),
    bank_account_type character varying(30),
    lindung_24h_employee bigint DEFAULT 0 NOT NULL,
    ytd_lindung_24h_employee bigint DEFAULT 0 NOT NULL,
    cp38_amount bigint DEFAULT 0 NOT NULL,
    ytd_cp38 bigint DEFAULT 0 NOT NULL,
    CONSTRAINT payroll_items_lindung_cp38_non_negative_check CHECK (((lindung_24h_employee >= 0) AND (ytd_lindung_24h_employee >= 0) AND (cp38_amount >= 0) AND (ytd_cp38 >= 0))),
    CONSTRAINT payroll_items_net_salary_non_negative CHECK ((net_salary >= 0)),
    CONSTRAINT payroll_items_non_negative_amounts_chk CHECK (((basic_salary >= 0) AND (gross_salary >= 0) AND ((taxable_gross IS NULL) OR (taxable_gross >= 0)) AND (total_allowances >= 0) AND (total_overtime >= 0) AND (total_bonus >= 0) AND (total_commission >= 0) AND (total_claims >= 0) AND (employer_cost >= 0))),
    CONSTRAINT payroll_items_pcb_non_negative CHECK ((pcb_amount >= 0))
);

--
-- Name: payroll_opening_balance_batches; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.payroll_opening_balance_batches (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    tax_year integer NOT NULL,
    as_of_month integer NOT NULL,
    source_system text NOT NULL,
    source_filename text,
    source_sha256 character varying(64) NOT NULL,
    status text DEFAULT 'draft'::text NOT NULL,
    employee_count integer DEFAULT 0 NOT NULL,
    control_total_gross bigint DEFAULT 0 NOT NULL,
    control_total_taxable_gross bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_taxable_gros_not_null NOT NULL,
    control_total_pcb bigint DEFAULT 0 NOT NULL,
    control_total_epf_employee bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_epf_employee_not_null NOT NULL,
    control_total_epf_employer bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_epf_employer_not_null NOT NULL,
    control_total_socso_employee bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_socso_employ_not_null NOT NULL,
    control_total_socso_employer bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_ba_control_total_socso_employ_not_null1 NOT NULL,
    control_total_eis_employee bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_eis_employee_not_null NOT NULL,
    control_total_eis_employer bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_eis_employer_not_null NOT NULL,
    control_total_lindung_24h_employee bigint DEFAULT 0 CONSTRAINT payroll_opening_balance_bat_control_total_lindung_24h__not_null NOT NULL,
    control_total_cp38 bigint DEFAULT 0 NOT NULL,
    control_total_zakat bigint DEFAULT 0 NOT NULL,
    notes text,
    imported_by uuid NOT NULL,
    imported_at timestamp with time zone DEFAULT now() NOT NULL,
    reconciled_by uuid,
    reconciled_at timestamp with time zone,
    reconciliation_notes text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT payroll_opening_balance_batc_control_total_lindung_24h_em_check CHECK ((control_total_lindung_24h_employee >= 0)),
    CONSTRAINT payroll_opening_balance_batc_control_total_socso_employee_check CHECK ((control_total_socso_employee >= 0)),
    CONSTRAINT payroll_opening_balance_batc_control_total_socso_employer_check CHECK ((control_total_socso_employer >= 0)),
    CONSTRAINT payroll_opening_balance_batch_control_total_taxable_gross_check CHECK ((control_total_taxable_gross >= 0)),
    CONSTRAINT payroll_opening_balance_batche_control_total_eis_employee_check CHECK ((control_total_eis_employee >= 0)),
    CONSTRAINT payroll_opening_balance_batche_control_total_eis_employer_check CHECK ((control_total_eis_employer >= 0)),
    CONSTRAINT payroll_opening_balance_batche_control_total_epf_employee_check CHECK ((control_total_epf_employee >= 0)),
    CONSTRAINT payroll_opening_balance_batche_control_total_epf_employer_check CHECK ((control_total_epf_employer >= 0)),
    CONSTRAINT payroll_opening_balance_batches_as_of_month_check CHECK (((as_of_month >= 1) AND (as_of_month <= 11))),
    CONSTRAINT payroll_opening_balance_batches_control_total_cp38_check CHECK ((control_total_cp38 >= 0)),
    CONSTRAINT payroll_opening_balance_batches_control_total_gross_check CHECK ((control_total_gross >= 0)),
    CONSTRAINT payroll_opening_balance_batches_control_total_pcb_check CHECK ((control_total_pcb >= 0)),
    CONSTRAINT payroll_opening_balance_batches_control_total_zakat_check CHECK ((control_total_zakat >= 0)),
    CONSTRAINT payroll_opening_balance_batches_employee_count_check CHECK ((employee_count >= 0)),
    CONSTRAINT payroll_opening_balance_batches_four_eyes_check CHECK (((status <> 'reconciled'::text) OR ((reconciled_by IS NOT NULL) AND (reconciled_at IS NOT NULL) AND (reconciled_by <> imported_by)))),
    CONSTRAINT payroll_opening_balance_batches_source_sha256_check CHECK (((source_sha256)::text ~ '^[0-9a-f]{64}$'::text)),
    CONSTRAINT payroll_opening_balance_batches_source_system_check CHECK ((btrim(source_system) <> ''::text)),
    CONSTRAINT payroll_opening_balance_batches_status_check CHECK ((status = ANY (ARRAY['draft'::text, 'reconciled'::text, 'superseded'::text]))),
    CONSTRAINT payroll_opening_balance_batches_tax_year_check CHECK (((tax_year >= 2000) AND (tax_year <= 2200)))
);

--
-- Name: payroll_runs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.payroll_runs (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    payroll_group_id uuid NOT NULL,
    period_year integer NOT NULL,
    period_month integer NOT NULL,
    period_start date NOT NULL,
    period_end date NOT NULL,
    pay_date date NOT NULL,
    status public.payroll_status DEFAULT 'draft'::public.payroll_status NOT NULL,
    total_gross bigint DEFAULT 0 NOT NULL,
    total_net bigint DEFAULT 0 NOT NULL,
    total_employer_cost bigint DEFAULT 0 NOT NULL,
    total_epf_employee bigint DEFAULT 0 NOT NULL,
    total_epf_employer bigint DEFAULT 0 NOT NULL,
    total_socso_employee bigint DEFAULT 0 NOT NULL,
    total_socso_employer bigint DEFAULT 0 NOT NULL,
    total_eis_employee bigint DEFAULT 0 NOT NULL,
    total_eis_employer bigint DEFAULT 0 NOT NULL,
    total_pcb bigint DEFAULT 0 NOT NULL,
    total_zakat bigint DEFAULT 0 NOT NULL,
    employee_count integer DEFAULT 0 NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    processed_by uuid,
    processed_at timestamp with time zone,
    approved_by uuid,
    approved_at timestamp with time zone,
    locked_at timestamp with time zone,
    locked_by uuid,
    notes text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    calculation_snapshot jsonb,
    cancelled_by uuid,
    cancelled_at timestamp with time zone,
    cancel_reason character varying(500),
    submitted_by uuid,
    tax_year integer NOT NULL,
    contribution_year integer NOT NULL,
    contribution_month integer NOT NULL,
    total_lindung_24h_employee bigint DEFAULT 0 NOT NULL,
    total_cp38 bigint DEFAULT 0 NOT NULL,
    calculation_mode text DEFAULT 'engine'::text NOT NULL,
    external_source_system text,
    external_source_sha256 character varying(64),
    external_review_notes text,
    CONSTRAINT payroll_runs_calculation_mode_check CHECK ((calculation_mode = ANY (ARRAY['engine'::text, 'external_verified'::text]))),
    CONSTRAINT payroll_runs_cancel_consistency_check CHECK (((status <> 'cancelled'::public.payroll_status) OR (cancelled_at IS NOT NULL))),
    CONSTRAINT payroll_runs_external_verified_metadata_check CHECK (((calculation_mode <> 'external_verified'::text) OR ((external_source_system IS NOT NULL) AND (btrim(external_source_system) <> ''::text) AND ((external_source_sha256)::text ~ '^[0-9a-f]{64}$'::text)))),
    CONSTRAINT payroll_runs_period_check CHECK (((period_month >= 1) AND (period_month <= 12) AND (period_start <= period_end))),
    CONSTRAINT payroll_runs_tax_contribution_check CHECK (((tax_year >= 2000) AND (tax_year <= 2200) AND ((contribution_year >= 2000) AND (contribution_year <= 2200)) AND ((contribution_month >= 1) AND (contribution_month <= 12)) AND (total_lindung_24h_employee >= 0) AND (total_cp38 >= 0))),
    CONSTRAINT payroll_runs_version_count_check CHECK (((version > 0) AND (employee_count >= 0)))
);

--
-- Name: pcb_brackets; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pcb_brackets (
    id uuid DEFAULT uuidv7() NOT NULL,
    chargeable_income_from bigint NOT NULL,
    chargeable_income_to bigint NOT NULL,
    tax_rate_percent numeric(5,2) NOT NULL,
    cumulative_tax bigint NOT NULL,
    effective_year integer NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    rule_set_id uuid,
    CONSTRAINT pcb_brackets_range_check CHECK (((chargeable_income_from >= 0) AND (chargeable_income_to >= chargeable_income_from))),
    CONSTRAINT pcb_brackets_rate_check CHECK (((tax_rate_percent >= (0)::numeric) AND (tax_rate_percent <= (100)::numeric) AND (cumulative_tax >= 0))),
    CONSTRAINT pcb_brackets_year_check CHECK (((effective_year >= 2000) AND (effective_year <= 2200)))
);

--
-- Name: pcb_reliefs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pcb_reliefs (
    id uuid DEFAULT uuidv7() NOT NULL,
    relief_type character varying(50) NOT NULL,
    amount bigint NOT NULL,
    effective_year integer NOT NULL,
    description character varying(255),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    rule_set_id uuid,
    CONSTRAINT pcb_reliefs_amount_year_check CHECK (((amount >= 0) AND ((effective_year >= 2000) AND (effective_year <= 2200))))
);

--
-- Name: platform_settings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.platform_settings (
    key character varying(100) NOT NULL,
    value text NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_by uuid
);

--
-- Name: push_outbox; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.push_outbox (
    id uuid DEFAULT uuidv7() NOT NULL,
    subscription_id uuid NOT NULL,
    user_id uuid NOT NULL,
    company_id uuid,
    notification_id uuid,
    title character varying(255) NOT NULL,
    body text NOT NULL,
    url character varying(255) DEFAULT '/portal/notifications'::character varying NOT NULL,
    tag character varying(100),
    status character varying(20) DEFAULT 'pending'::character varying NOT NULL,
    attempts integer DEFAULT 0 NOT NULL,
    max_attempts integer DEFAULT 4 NOT NULL,
    next_retry_at timestamp with time zone DEFAULT now() NOT NULL,
    last_error text,
    sent_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT push_outbox_status_check CHECK (((status)::text = ANY (ARRAY[('pending'::character varying)::text, ('sent'::character varying)::text, ('failed'::character varying)::text, ('gone'::character varying)::text])))
);

--
-- Name: push_subscriptions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.push_subscriptions (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    company_id uuid,
    session_id uuid,
    endpoint text NOT NULL,
    p256dh text NOT NULL,
    auth text NOT NULL,
    user_agent text,
    failure_count integer DEFAULT 0 NOT NULL,
    last_error text,
    last_seen_at timestamp with time zone DEFAULT now() NOT NULL,
    revoked_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: refresh_tokens; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.refresh_tokens (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    token_hash character varying(255) NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    revoked boolean DEFAULT false NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    session_id uuid NOT NULL,
    revoked_at timestamp with time zone
);

--
-- Name: salary_history; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.salary_history (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    old_salary bigint NOT NULL,
    new_salary bigint NOT NULL,
    effective_date date NOT NULL,
    reason character varying(255),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    company_id uuid NOT NULL,
    change_type character varying(30) DEFAULT 'adjustment'::character varying NOT NULL,
    notes character varying(500),
    approved_by uuid,
    approved_at timestamp with time zone,
    CONSTRAINT salary_history_approval_pair_check CHECK (((approved_by IS NULL) OR (approved_at IS NOT NULL))),
    CONSTRAINT salary_history_change_type_check CHECK (((change_type)::text = ANY (ARRAY[('new_hire'::character varying)::text, ('increment'::character varying)::text, ('promotion'::character varying)::text, ('demotion'::character varying)::text, ('contract_change'::character varying)::text, ('correction'::character varying)::text, ('backdated_adjustment'::character varying)::text, ('termination'::character varying)::text, ('adjustment'::character varying)::text]))),
    CONSTRAINT salary_history_non_negative_chk CHECK (((old_salary >= 0) AND (new_salary >= 0)))
);

--
-- Name: shift_templates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shift_templates (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(60) NOT NULL,
    start_time time without time zone NOT NULL,
    end_time time without time zone NOT NULL,
    grace_minutes integer DEFAULT 15 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    is_open boolean DEFAULT false NOT NULL,
    CONSTRAINT shift_templates_grace_check CHECK (((grace_minutes >= 0) AND (grace_minutes <= 120))),
    CONSTRAINT shift_templates_times_check CHECK (((is_open AND (start_time = '00:00:00'::time without time zone) AND (end_time = '00:00:00'::time without time zone) AND (grace_minutes = 0)) OR ((NOT is_open) AND (start_time <> end_time))))
);

--
-- Name: socso_rates; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.socso_rates (
    id uuid DEFAULT uuidv7() NOT NULL,
    wage_from bigint NOT NULL,
    wage_to bigint NOT NULL,
    first_cat_employee bigint NOT NULL,
    first_cat_employer bigint NOT NULL,
    second_cat_employer bigint NOT NULL,
    effective_from date NOT NULL,
    effective_to date,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    rule_set_id uuid,
    CONSTRAINT socso_rates_contributions_check CHECK (((first_cat_employee >= 0) AND (first_cat_employer >= 0) AND (second_cat_employer >= 0))),
    CONSTRAINT socso_rates_effective_dates_check CHECK (((effective_to IS NULL) OR (effective_to >= effective_from))),
    CONSTRAINT socso_rates_range_check CHECK (((wage_from >= 0) AND (wage_to >= wage_from)))
);

--
-- Name: statutory_rule_sets; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.statutory_rule_sets (
    id uuid DEFAULT uuidv7() NOT NULL,
    dataset_key text NOT NULL,
    rule_code text NOT NULL,
    effective_from date NOT NULL,
    effective_to date,
    status text DEFAULT 'prototype'::text NOT NULL,
    source_url text,
    source_version text,
    source_sha256 character varying(64),
    verification_notes text,
    verified_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT statutory_rule_sets_code_check CHECK ((rule_code = ANY (ARRAY['epf'::text, 'socso'::text, 'eis'::text, 'pcb'::text, 'lindung_24h'::text]))),
    CONSTRAINT statutory_rule_sets_dataset_key_check CHECK ((dataset_key ~ '^[a-z0-9][a-z0-9._-]*$'::text)),
    CONSTRAINT statutory_rule_sets_dates_check CHECK (((effective_to IS NULL) OR (effective_to >= effective_from))),
    CONSTRAINT statutory_rule_sets_legacy_never_verified_check CHECK (((status <> 'verified'::text) OR (dataset_key !~ '^legacy-prototype-'::text))),
    CONSTRAINT statutory_rule_sets_status_check CHECK ((status = ANY (ARRAY['prototype'::text, 'verified'::text, 'retired'::text]))),
    CONSTRAINT statutory_rule_sets_verified_finite_end_check CHECK (((status <> 'verified'::text) OR (effective_to IS NOT NULL))),
    CONSTRAINT statutory_rule_sets_verified_metadata_check CHECK (((status <> 'verified'::text) OR ((source_url IS NOT NULL) AND (btrim(source_url) <> ''::text) AND (source_version IS NOT NULL) AND (btrim(source_version) <> ''::text) AND ((source_sha256)::text ~ '^[0-9a-f]{64}$'::text) AND (verified_at IS NOT NULL))))
);

--
-- Name: team_members; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.team_members (
    id uuid DEFAULT uuidv7() NOT NULL,
    team_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    role character varying(20) DEFAULT 'member'::character varying NOT NULL,
    joined_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT team_members_role_check CHECK (((role)::text = ANY (ARRAY[('member'::character varying)::text, ('lead'::character varying)::text])))
);

--
-- Name: teams; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.teams (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) NOT NULL,
    description text,
    tag character varying(50) DEFAULT 'general'::character varying NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

--
-- Name: tp3_records; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tp3_records (
    id uuid DEFAULT uuidv7() NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL,
    previous_employer_name character varying(255),
    previous_income_ytd bigint DEFAULT 0 NOT NULL,
    previous_epf_ytd bigint DEFAULT 0 NOT NULL,
    previous_pcb_ytd bigint DEFAULT 0 NOT NULL,
    previous_socso_ytd bigint DEFAULT 0 NOT NULL,
    previous_zakat_ytd bigint DEFAULT 0 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    company_id uuid NOT NULL,
    CONSTRAINT tp3_records_tax_year_check CHECK (((tax_year >= 2000) AND (tax_year <= 2200))),
    CONSTRAINT tp3_records_ytd_non_negative_check CHECK (((previous_income_ytd >= 0) AND (previous_epf_ytd >= 0) AND (previous_pcb_ytd >= 0) AND (previous_socso_ytd >= 0) AND (previous_zakat_ytd >= 0)))
);

--
-- Name: uploaded_files; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.uploaded_files (
    stored_name character varying(200) NOT NULL,
    company_id uuid NOT NULL,
    uploaded_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    file_size_bytes bigint DEFAULT 0 NOT NULL,
    CONSTRAINT uploaded_files_stored_name_safe_chk CHECK ((((stored_name)::text ~ '^[^/\\:]{1,200}$'::text) AND ((stored_name)::text !~~ '%..%'::text)))
);

--
-- Name: user_companies; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_companies (
    user_id uuid NOT NULL,
    company_id uuid NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

--
-- Name: user_group_members; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_group_members (
    group_id uuid NOT NULL,
    user_id uuid NOT NULL,
    added_at timestamp with time zone DEFAULT now() NOT NULL,
    added_by uuid
);

--
-- Name: user_group_permissions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_group_permissions (
    group_id uuid NOT NULL,
    permission character varying(64) NOT NULL,
    granted_at timestamp with time zone DEFAULT now() NOT NULL,
    granted_by uuid,
    CONSTRAINT user_group_permissions_no_platform_only_check CHECK (((permission)::text <> ALL (ARRAY[('manage_companies'::character varying)::text, ('manage_platform_settings'::character varying)::text, ('manage_backups'::character varying)::text, ('manage_users'::character varying)::text])))
);

--
-- Name: user_groups; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_groups (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    name character varying(100) NOT NULL,
    description text,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT user_groups_name_not_blank CHECK ((btrim((name)::text) <> ''::text))
);

--
-- Name: user_sessions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_sessions (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    user_agent text,
    ip_address inet,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    last_seen_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    revoked_at timestamp with time zone
);

--
-- Name: user_totp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_totp (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    secret_encrypted text NOT NULL,
    enabled boolean DEFAULT false NOT NULL,
    confirmed_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    last_used_step bigint,
    failed_attempts integer DEFAULT 0 NOT NULL,
    locked_until timestamp with time zone,
    code_login_failed_attempts integer DEFAULT 0 NOT NULL,
    code_login_locked_until timestamp with time zone
);

--
-- Name: user_totp_backup_codes; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_totp_backup_codes (
    id uuid DEFAULT uuidv7() NOT NULL,
    user_id uuid NOT NULL,
    code_hash character varying(255) NOT NULL,
    used_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    code_lookup_hash character varying(64)
);

--
-- Name: users; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.users (
    id uuid DEFAULT uuidv7() NOT NULL,
    email character varying(255) NOT NULL,
    password_hash character varying(255) NOT NULL,
    full_name character varying(255) NOT NULL,
    company_id uuid,
    employee_id uuid,
    is_active boolean DEFAULT true NOT NULL,
    last_login timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    must_change_password boolean DEFAULT false NOT NULL,
    roles character varying(50)[] DEFAULT ARRAY['employee'::character varying(50)] NOT NULL,
    deleted_at timestamp with time zone,
    deleted_by uuid,
    failed_login_attempts integer DEFAULT 0 NOT NULL,
    login_locked_until timestamp with time zone,
    step_up_failed_attempts integer DEFAULT 0 NOT NULL,
    step_up_locked_until timestamp with time zone,
    archived_at timestamp with time zone,
    CONSTRAINT users_employee_company_required_check CHECK (((employee_id IS NULL) OR (company_id IS NOT NULL))),
    CONSTRAINT users_roles_valid CHECK (((cardinality(roles) >= 1) AND (roles <@ ARRAY['super_admin'::character varying(50), 'admin'::character varying(50), 'manager'::character varying(50), 'payroll_admin'::character varying(50), 'hr_manager'::character varying(50), 'finance'::character varying(50), 'exec'::character varying(50), 'employee'::character varying(50)])))
);

--
-- Name: working_day_config; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.working_day_config (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    day_of_week smallint NOT NULL,
    is_working_day boolean DEFAULT true NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT working_day_config_day_of_week_check CHECK (((day_of_week >= 0) AND (day_of_week <= 6)))
);

--
-- Name: attendance_device_challenges attendance_device_challenges_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_device_challenges
    ADD CONSTRAINT attendance_device_challenges_pkey PRIMARY KEY (id);

--
-- Name: attendance_kiosk_credentials attendance_kiosk_credentials_id_company_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_kiosk_credentials
    ADD CONSTRAINT attendance_kiosk_credentials_id_company_key UNIQUE (id, company_id);

--
-- Name: attendance_kiosk_credentials attendance_kiosk_credentials_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_kiosk_credentials
    ADD CONSTRAINT attendance_kiosk_credentials_pkey PRIMARY KEY (id);

--
-- Name: attendance_network_dismissals attendance_network_dismissals_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_network_dismissals
    ADD CONSTRAINT attendance_network_dismissals_pkey PRIMARY KEY (id);

--
-- Name: attendance_network_observations attendance_network_observations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_network_observations
    ADD CONSTRAINT attendance_network_observations_pkey PRIMARY KEY (id);

--
-- Name: attendance_personal_qr_tokens attendance_personal_qr_tokens_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_personal_qr_tokens
    ADD CONSTRAINT attendance_personal_qr_tokens_pkey PRIMARY KEY (id);

--
-- Name: attendance_personal_qr_tokens attendance_personal_qr_tokens_token_hash_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_personal_qr_tokens
    ADD CONSTRAINT attendance_personal_qr_tokens_token_hash_key UNIQUE (token_hash);

--
-- Name: attendance_qr_token_claims attendance_qr_token_claims_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_token_claims
    ADD CONSTRAINT attendance_qr_token_claims_pkey PRIMARY KEY (id);

--
-- Name: attendance_qr_token_claims attendance_qr_token_claims_token_employee_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_token_claims
    ADD CONSTRAINT attendance_qr_token_claims_token_employee_key UNIQUE (token_id, employee_id);

--
-- Name: attendance_qr_tokens attendance_qr_tokens_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_tokens
    ADD CONSTRAINT attendance_qr_tokens_pkey PRIMARY KEY (id);

--
-- Name: attendance_qr_tokens attendance_qr_tokens_token_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_tokens
    ADD CONSTRAINT attendance_qr_tokens_token_key UNIQUE (token);

--
-- Name: attendance_records attendance_records_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_records
    ADD CONSTRAINT attendance_records_pkey PRIMARY KEY (id);

--
-- Name: audit_logs audit_logs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_logs
    ADD CONSTRAINT audit_logs_pkey PRIMARY KEY (id);

--
-- Name: background_jobs background_jobs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.background_jobs
    ADD CONSTRAINT background_jobs_pkey PRIMARY KEY (id);

--
-- Name: bulk_import_sessions bulk_import_sessions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bulk_import_sessions
    ADD CONSTRAINT bulk_import_sessions_pkey PRIMARY KEY (id);

--
-- Name: claims claims_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_pkey PRIMARY KEY (id);

--
-- Name: claims claims_receipt_url_scheme_chk; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.claims
    ADD CONSTRAINT claims_receipt_url_scheme_chk CHECK (((receipt_url IS NULL) OR ((receipt_url)::text = ''::text) OR ((receipt_url)::text ~~ '/api/uploads/%'::text))) NOT VALID;

--
-- Name: companies companies_logo_url_scheme_chk; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.companies
    ADD CONSTRAINT companies_logo_url_scheme_chk CHECK (((logo_url IS NULL) OR ((logo_url)::text = ''::text) OR (((logo_url)::text !~ '(\.\.|\\)'::text) AND ((logo_url)::text ~* '^(/api/uploads/[^/]+$|https://)'::text)))) NOT VALID;

--
-- Name: companies companies_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.companies
    ADD CONSTRAINT companies_pkey PRIMARY KEY (id);

--
-- Name: company_locations company_locations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_locations
    ADD CONSTRAINT company_locations_pkey PRIMARY KEY (id);

--
-- Name: company_networks company_networks_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_networks
    ADD CONSTRAINT company_networks_pkey PRIMARY KEY (id);

--
-- Name: company_settings company_settings_company_id_category_key_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_settings
    ADD CONSTRAINT company_settings_company_id_category_key_key UNIQUE (company_id, category, key);

--
-- Name: company_settings company_settings_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_settings
    ADD CONSTRAINT company_settings_pkey PRIMARY KEY (id);

--
-- Name: company_work_schedules company_work_schedules_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_work_schedules
    ADD CONSTRAINT company_work_schedules_pkey PRIMARY KEY (id);

--
-- Name: document_categories document_categories_company_id_name_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.document_categories
    ADD CONSTRAINT document_categories_company_id_name_key UNIQUE (company_id, name);

--
-- Name: document_categories document_categories_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.document_categories
    ADD CONSTRAINT document_categories_pkey PRIMARY KEY (id);

--
-- Name: documents documents_file_url_scheme_chk; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.documents
    ADD CONSTRAINT documents_file_url_scheme_chk CHECK ((((file_url)::text = ''::text) OR ((file_url)::text ~~ '/api/uploads/%'::text) OR ((file_url)::text ~* '^https://'::text))) NOT VALID;

--
-- Name: documents documents_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.documents
    ADD CONSTRAINT documents_pkey PRIMARY KEY (id);

--
-- Name: eis_rates eis_rates_no_overlapping_bands; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.eis_rates
    ADD CONSTRAINT eis_rates_no_overlapping_bands EXCLUDE USING gist (rule_set_id WITH =, int8range(wage_from, wage_to, '[]'::text) WITH &&, daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]'::text) WITH &&) WHERE ((rule_set_id IS NOT NULL));

--
-- Name: eis_rates eis_rates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.eis_rates
    ADD CONSTRAINT eis_rates_pkey PRIMARY KEY (id);

--
-- Name: email_logs email_logs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_logs
    ADD CONSTRAINT email_logs_pkey PRIMARY KEY (id);

--
-- Name: email_templates email_templates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_templates
    ADD CONSTRAINT email_templates_pkey PRIMARY KEY (id);

--
-- Name: employee_allowances employee_allowances_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_allowances
    ADD CONSTRAINT employee_allowances_pkey PRIMARY KEY (id);

--
-- Name: employee_attendance_devices employee_attendance_devices_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_attendance_devices
    ADD CONSTRAINT employee_attendance_devices_pkey PRIMARY KEY (id);

--
-- Name: employee_cp38_directives employee_cp38_directives_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_cp38_directives
    ADD CONSTRAINT employee_cp38_directives_pkey PRIMARY KEY (id);

--
-- Name: employee_dated_shifts employee_dated_shifts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_dated_shifts
    ADD CONSTRAINT employee_dated_shifts_pkey PRIMARY KEY (employee_id, work_date);

--
-- Name: employee_opening_balances employee_opening_balances_batch_emp_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_opening_balances
    ADD CONSTRAINT employee_opening_balances_batch_emp_key UNIQUE (batch_id, employee_id);

--
-- Name: employee_opening_balances employee_opening_balances_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_opening_balances
    ADD CONSTRAINT employee_opening_balances_pkey PRIMARY KEY (id);

--
-- Name: employee_shift_off_days employee_shift_off_days_employee_date_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_shift_off_days
    ADD CONSTRAINT employee_shift_off_days_employee_date_key UNIQUE (employee_id, work_date);

--
-- Name: employee_shift_off_days employee_shift_off_days_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_shift_off_days
    ADD CONSTRAINT employee_shift_off_days_pkey PRIMARY KEY (id);

--
-- Name: employee_tp1_claims employee_tp1_claims_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_tp1_claims
    ADD CONSTRAINT employee_tp1_claims_pkey PRIMARY KEY (id);

--
-- Name: employee_work_schedules employee_work_schedules_employee_day_effective_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_employee_day_effective_key UNIQUE (employee_id, day_of_week, effective_from);

--
-- Name: employee_work_schedules employee_work_schedules_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_pkey PRIMARY KEY (id);

--
-- Name: employees employees_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employees
    ADD CONSTRAINT employees_pkey PRIMARY KEY (id);

--
-- Name: epf_rates epf_rates_no_overlapping_bands; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.epf_rates
    ADD CONSTRAINT epf_rates_no_overlapping_bands EXCLUDE USING gist (rule_set_id WITH =, category WITH =, int8range(wage_from, wage_to, '[]'::text) WITH &&, daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]'::text) WITH &&) WHERE ((rule_set_id IS NOT NULL));

--
-- Name: epf_rates epf_rates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.epf_rates
    ADD CONSTRAINT epf_rates_pkey PRIMARY KEY (id);

--
-- Name: holidays holidays_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.holidays
    ADD CONSTRAINT holidays_pkey PRIMARY KEY (id);

--
-- Name: leave_balances leave_balances_employee_id_leave_type_id_year_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_balances
    ADD CONSTRAINT leave_balances_employee_id_leave_type_id_year_key UNIQUE (employee_id, leave_type_id, year);

--
-- Name: leave_balances leave_balances_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_balances
    ADD CONSTRAINT leave_balances_pkey PRIMARY KEY (id);

--
-- Name: leave_requests leave_requests_attachment_url_scheme_chk; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.leave_requests
    ADD CONSTRAINT leave_requests_attachment_url_scheme_chk CHECK (((attachment_url IS NULL) OR ((attachment_url)::text = ''::text) OR ((attachment_url)::text ~~ '/api/uploads/%'::text))) NOT VALID;

--
-- Name: leave_requests leave_requests_id_company_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_id_company_key UNIQUE (id, company_id);

--
-- Name: leave_requests leave_requests_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_pkey PRIMARY KEY (id);

--
-- Name: leave_types leave_types_company_id_name_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_types
    ADD CONSTRAINT leave_types_company_id_name_key UNIQUE (company_id, name);

--
-- Name: leave_types leave_types_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_types
    ADD CONSTRAINT leave_types_pkey PRIMARY KEY (id);

--
-- Name: lindung_24h_rates lindung_24h_rates_no_overlapping_bands; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lindung_24h_rates
    ADD CONSTRAINT lindung_24h_rates_no_overlapping_bands EXCLUDE USING gist (rule_set_id WITH =, int8range(wage_from, wage_to, '[]'::text) WITH &&, daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]'::text) WITH &&);

--
-- Name: lindung_24h_rates lindung_24h_rates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lindung_24h_rates
    ADD CONSTRAINT lindung_24h_rates_pkey PRIMARY KEY (id);

--
-- Name: merit_entries merit_entries_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_entries
    ADD CONSTRAINT merit_entries_pkey PRIMARY KEY (id);

--
-- Name: merit_items merit_items_id_company_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_items
    ADD CONSTRAINT merit_items_id_company_key UNIQUE (id, company_id);

--
-- Name: merit_items merit_items_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_items
    ADD CONSTRAINT merit_items_pkey PRIMARY KEY (id);

--
-- Name: mfa_challenges mfa_challenges_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mfa_challenges
    ADD CONSTRAINT mfa_challenges_pkey PRIMARY KEY (jti);

--
-- Name: notifications notifications_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notifications
    ADD CONSTRAINT notifications_pkey PRIMARY KEY (id);

--
-- Name: oauth2_accounts oauth2_accounts_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.oauth2_accounts
    ADD CONSTRAINT oauth2_accounts_pkey PRIMARY KEY (id);

--
-- Name: oauth2_accounts oauth2_accounts_provider_provider_user_id_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.oauth2_accounts
    ADD CONSTRAINT oauth2_accounts_provider_provider_user_id_key UNIQUE (provider, provider_user_id);

--
-- Name: oauth2_states oauth2_states_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.oauth2_states
    ADD CONSTRAINT oauth2_states_pkey PRIMARY KEY (state);

--
-- Name: overtime_applications overtime_applications_id_company_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_id_company_key UNIQUE (id, company_id);

--
-- Name: overtime_applications overtime_applications_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_pkey PRIMARY KEY (id);

--
-- Name: passkey_challenges passkey_challenges_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.passkey_challenges
    ADD CONSTRAINT passkey_challenges_pkey PRIMARY KEY (id);

--
-- Name: passkey_credentials passkey_credentials_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.passkey_credentials
    ADD CONSTRAINT passkey_credentials_pkey PRIMARY KEY (id);

--
-- Name: password_reset_requests password_reset_requests_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.password_reset_requests
    ADD CONSTRAINT password_reset_requests_pkey PRIMARY KEY (id);

--
-- Name: payroll_entries payroll_entries_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_pkey PRIMARY KEY (id);

--
-- Name: payroll_groups payroll_groups_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_groups
    ADD CONSTRAINT payroll_groups_pkey PRIMARY KEY (id);

--
-- Name: payroll_item_details payroll_item_details_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_item_details
    ADD CONSTRAINT payroll_item_details_pkey PRIMARY KEY (id);

--
-- Name: payroll_items payroll_items_payroll_run_id_employee_id_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_items
    ADD CONSTRAINT payroll_items_payroll_run_id_employee_id_key UNIQUE (payroll_run_id, employee_id);

--
-- Name: payroll_items payroll_items_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_items
    ADD CONSTRAINT payroll_items_pkey PRIMARY KEY (id);

--
-- Name: payroll_opening_balance_batches payroll_opening_balance_batches_id_company_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_opening_balance_batches
    ADD CONSTRAINT payroll_opening_balance_batches_id_company_key UNIQUE (id, company_id);

--
-- Name: payroll_opening_balance_batches payroll_opening_balance_batches_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_opening_balance_batches
    ADD CONSTRAINT payroll_opening_balance_batches_pkey PRIMARY KEY (id);

--
-- Name: payroll_runs payroll_runs_company_id_payroll_group_id_period_year_period_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_company_id_payroll_group_id_period_year_period_key UNIQUE (company_id, payroll_group_id, period_year, period_month, version);

--
-- Name: payroll_runs payroll_runs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_pkey PRIMARY KEY (id);

--
-- Name: pcb_brackets pcb_brackets_no_overlapping_bands; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pcb_brackets
    ADD CONSTRAINT pcb_brackets_no_overlapping_bands EXCLUDE USING gist (rule_set_id WITH =, effective_year WITH =, int8range(chargeable_income_from, chargeable_income_to, '[]'::text) WITH &&) WHERE ((rule_set_id IS NOT NULL));

--
-- Name: pcb_brackets pcb_brackets_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pcb_brackets
    ADD CONSTRAINT pcb_brackets_pkey PRIMARY KEY (id);

--
-- Name: pcb_reliefs pcb_reliefs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pcb_reliefs
    ADD CONSTRAINT pcb_reliefs_pkey PRIMARY KEY (id);

--
-- Name: platform_settings platform_settings_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.platform_settings
    ADD CONSTRAINT platform_settings_pkey PRIMARY KEY (key);

--
-- Name: push_outbox push_outbox_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_outbox
    ADD CONSTRAINT push_outbox_pkey PRIMARY KEY (id);

--
-- Name: push_outbox push_outbox_url_relative_chk; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.push_outbox
    ADD CONSTRAINT push_outbox_url_relative_chk CHECK (((url)::text ~ '^/([^/\\].*)?$'::text)) NOT VALID;

--
-- Name: push_subscriptions push_subscriptions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_subscriptions
    ADD CONSTRAINT push_subscriptions_pkey PRIMARY KEY (id);

--
-- Name: refresh_tokens refresh_tokens_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.refresh_tokens
    ADD CONSTRAINT refresh_tokens_pkey PRIMARY KEY (id);

--
-- Name: refresh_tokens refresh_tokens_token_hash_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.refresh_tokens
    ADD CONSTRAINT refresh_tokens_token_hash_key UNIQUE (token_hash);

--
-- Name: salary_history salary_history_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.salary_history
    ADD CONSTRAINT salary_history_pkey PRIMARY KEY (id);

--
-- Name: shift_templates shift_templates_id_company_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shift_templates
    ADD CONSTRAINT shift_templates_id_company_key UNIQUE (id, company_id);

--
-- Name: shift_templates shift_templates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shift_templates
    ADD CONSTRAINT shift_templates_pkey PRIMARY KEY (id);

--
-- Name: socso_rates socso_rates_no_overlapping_bands; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.socso_rates
    ADD CONSTRAINT socso_rates_no_overlapping_bands EXCLUDE USING gist (rule_set_id WITH =, int8range(wage_from, wage_to, '[]'::text) WITH &&, daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]'::text) WITH &&) WHERE ((rule_set_id IS NOT NULL));

--
-- Name: socso_rates socso_rates_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.socso_rates
    ADD CONSTRAINT socso_rates_pkey PRIMARY KEY (id);

--
-- Name: statutory_rule_sets statutory_rule_sets_dataset_key_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.statutory_rule_sets
    ADD CONSTRAINT statutory_rule_sets_dataset_key_key UNIQUE (dataset_key);

--
-- Name: statutory_rule_sets statutory_rule_sets_no_overlap; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.statutory_rule_sets
    ADD CONSTRAINT statutory_rule_sets_no_overlap EXCLUDE USING gist (rule_code WITH =, daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]'::text) WITH &&) WHERE ((status = 'verified'::text));

--
-- Name: statutory_rule_sets statutory_rule_sets_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.statutory_rule_sets
    ADD CONSTRAINT statutory_rule_sets_pkey PRIMARY KEY (id);

--
-- Name: team_members team_members_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.team_members
    ADD CONSTRAINT team_members_pkey PRIMARY KEY (id);

--
-- Name: team_members team_members_team_id_employee_id_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.team_members
    ADD CONSTRAINT team_members_team_id_employee_id_key UNIQUE (team_id, employee_id);

--
-- Name: teams teams_company_id_name_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.teams
    ADD CONSTRAINT teams_company_id_name_key UNIQUE (company_id, name);

--
-- Name: teams teams_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.teams
    ADD CONSTRAINT teams_pkey PRIMARY KEY (id);

--
-- Name: tp3_records tp3_records_employee_id_tax_year_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tp3_records
    ADD CONSTRAINT tp3_records_employee_id_tax_year_key UNIQUE (employee_id, tax_year);

--
-- Name: tp3_records tp3_records_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tp3_records
    ADD CONSTRAINT tp3_records_pkey PRIMARY KEY (id);

--
-- Name: uploaded_files uploaded_files_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uploaded_files
    ADD CONSTRAINT uploaded_files_pkey PRIMARY KEY (stored_name);

--
-- Name: user_companies user_companies_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_companies
    ADD CONSTRAINT user_companies_pkey PRIMARY KEY (user_id, company_id);

--
-- Name: user_group_members user_group_members_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_members
    ADD CONSTRAINT user_group_members_pkey PRIMARY KEY (group_id, user_id);

--
-- Name: user_group_permissions user_group_permissions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_permissions
    ADD CONSTRAINT user_group_permissions_pkey PRIMARY KEY (group_id, permission);

--
-- Name: user_groups user_groups_company_name_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_groups
    ADD CONSTRAINT user_groups_company_name_key UNIQUE (company_id, name);

--
-- Name: user_groups user_groups_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_groups
    ADD CONSTRAINT user_groups_pkey PRIMARY KEY (id);

--
-- Name: user_sessions user_sessions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_sessions
    ADD CONSTRAINT user_sessions_pkey PRIMARY KEY (id);

--
-- Name: user_totp_backup_codes user_totp_backup_codes_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_totp_backup_codes
    ADD CONSTRAINT user_totp_backup_codes_pkey PRIMARY KEY (id);

--
-- Name: user_totp user_totp_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_totp
    ADD CONSTRAINT user_totp_pkey PRIMARY KEY (id);

--
-- Name: user_totp user_totp_user_id_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_totp
    ADD CONSTRAINT user_totp_user_id_key UNIQUE (user_id);

--
-- Name: users users_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);

--
-- Name: working_day_config working_day_config_company_id_day_of_week_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.working_day_config
    ADD CONSTRAINT working_day_config_company_id_day_of_week_key UNIQUE (company_id, day_of_week);

--
-- Name: working_day_config working_day_config_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.working_day_config
    ADD CONSTRAINT working_day_config_pkey PRIMARY KEY (id);

--
-- Name: attendance_auto_absent_one_per_employee_day; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX attendance_auto_absent_one_per_employee_day ON public.attendance_records USING btree (employee_id, check_in_at) WHERE ((created_by IS NULL) AND ((status)::text = 'absent'::text) AND ((method)::text = 'manual'::text) AND (notes = 'Auto-marked absent (no check-in recorded)'::text));

--
-- Name: attendance_one_open_per_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX attendance_one_open_per_employee ON public.attendance_records USING btree (employee_id) WHERE (check_out_at IS NULL);

--
-- Name: attendance_qr_token_claims_employee_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX attendance_qr_token_claims_employee_idx ON public.attendance_qr_token_claims USING btree (company_id, employee_id);

--
-- Name: attendance_qr_token_claims_expires_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX attendance_qr_token_claims_expires_idx ON public.attendance_qr_token_claims USING btree (expires_at) WHERE (consumed_at IS NULL);

--
-- Name: attendance_qr_tokens_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX attendance_qr_tokens_id_company_key ON public.attendance_qr_tokens USING btree (id, company_id);

--
-- Name: background_jobs_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX background_jobs_company_created ON public.background_jobs USING btree (company_id, created_at DESC);

--
-- Name: background_jobs_one_active_employee_import; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX background_jobs_one_active_employee_import ON public.background_jobs USING btree (company_id, ((payload ->> 'session_id'::text))) WHERE (((job_type)::text = 'employee_import'::text) AND (status = ANY (ARRAY['queued'::text, 'running'::text])) AND ((payload ->> 'session_id'::text) IS NOT NULL));

--
-- Name: background_jobs_one_active_payroll_run; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX background_jobs_one_active_payroll_run ON public.background_jobs USING btree (company_id, ((payload ->> 'payroll_group_id'::text)), ((payload ->> 'period_year'::text)), ((payload ->> 'period_month'::text))) WHERE (((job_type)::text = 'payroll_run'::text) AND (status = ANY (ARRAY['pending'::text, 'running'::text])));

--
-- Name: document_categories_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX document_categories_id_company_key ON public.document_categories USING btree (id, company_id);

--
-- Name: eis_rates_natural_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX eis_rates_natural_key ON public.eis_rates USING btree (rule_set_id, effective_from, wage_from, wage_to) NULLS NOT DISTINCT;

--
-- Name: email_templates_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX email_templates_id_company_key ON public.email_templates USING btree (id, company_id);

--
-- Name: employee_attendance_devices_one_approved_per_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX employee_attendance_devices_one_approved_per_employee ON public.employee_attendance_devices USING btree (employee_id) WHERE ((status)::text = 'approved'::text);

--
-- Name: employee_attendance_devices_unique_approved_key_per_company; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX employee_attendance_devices_unique_approved_key_per_company ON public.employee_attendance_devices USING btree (company_id, public_key_fingerprint) WHERE ((status)::text = 'approved'::text);

--
-- Name: employee_shift_off_days_company_date_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX employee_shift_off_days_company_date_idx ON public.employee_shift_off_days USING btree (company_id, work_date);

--
-- Name: employees_company_employee_number_active; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX employees_company_employee_number_active ON public.employees USING btree (company_id, employee_number) WHERE (deleted_at IS NULL);

--
-- Name: employees_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX employees_id_company_key ON public.employees USING btree (id, company_id);

--
-- Name: epf_rates_natural_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX epf_rates_natural_key ON public.epf_rates USING btree (rule_set_id, category, effective_from, wage_from, wage_to) NULLS NOT DISTINCT;

--
-- Name: idx_attendance_company_date; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_company_date ON public.attendance_records USING btree (company_id, check_in_at DESC);

--
-- Name: idx_attendance_company_open_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_company_open_active ON public.attendance_records USING btree (company_id, check_in_at DESC) WHERE ((check_out_at IS NULL) AND ((status)::text <> 'absent'::text));

--
-- Name: idx_attendance_company_outside_geofence; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_company_outside_geofence ON public.attendance_records USING btree (company_id, check_in_at DESC) WHERE (is_outside_geofence = true);

--
-- Name: idx_attendance_device_challenges_company_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_device_challenges_company_id ON public.attendance_device_challenges USING btree (company_id);

--
-- Name: idx_attendance_device_challenges_employee_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_device_challenges_employee_id ON public.attendance_device_challenges USING btree (employee_id);

--
-- Name: idx_attendance_device_challenges_expires_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_device_challenges_expires_at ON public.attendance_device_challenges USING btree (expires_at);

--
-- Name: idx_attendance_device_challenges_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_device_challenges_user_id ON public.attendance_device_challenges USING btree (user_id);

--
-- Name: idx_attendance_employee_recent; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_employee_recent ON public.attendance_records USING btree (employee_id, check_in_at DESC);

--
-- Name: idx_attendance_network_dismissals_expiry; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_network_dismissals_expiry ON public.attendance_network_dismissals USING btree (expires_at);

--
-- Name: idx_attendance_network_dismissals_unique; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_attendance_network_dismissals_unique ON public.attendance_network_dismissals USING btree (company_id, network, prefix_len);

--
-- Name: idx_attendance_network_obs_candidates; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_network_obs_candidates ON public.attendance_network_observations USING btree (company_id, network, prefix_len);

--
-- Name: idx_attendance_network_obs_last_seen; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_network_obs_last_seen ON public.attendance_network_observations USING btree (last_seen_at);

--
-- Name: idx_attendance_network_obs_unique; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_attendance_network_obs_unique ON public.attendance_network_observations USING btree (company_id, employee_id, network, prefix_len);

--
-- Name: idx_attendance_network_observations_employee_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_network_observations_employee_id ON public.attendance_network_observations USING btree (employee_id);

--
-- Name: idx_attendance_personal_qr_expires; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_personal_qr_expires ON public.attendance_personal_qr_tokens USING btree (expires_at);

--
-- Name: idx_attendance_personal_qr_tokens_company_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_personal_qr_tokens_company_id ON public.attendance_personal_qr_tokens USING btree (company_id);

--
-- Name: idx_attendance_personal_qr_tokens_employee_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_personal_qr_tokens_employee_id ON public.attendance_personal_qr_tokens USING btree (employee_id);

--
-- Name: idx_attendance_personal_qr_tokens_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_personal_qr_tokens_user_id ON public.attendance_personal_qr_tokens USING btree (user_id);

--
-- Name: idx_attendance_qr_token_ref; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_qr_token_ref ON public.attendance_records USING btree (qr_token_id) WHERE (qr_token_id IS NOT NULL);

--
-- Name: idx_attendance_qr_tokens_expires_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_qr_tokens_expires_at ON public.attendance_qr_tokens USING btree (expires_at);

--
-- Name: idx_attendance_qr_tokens_issuer; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_qr_tokens_issuer ON public.attendance_qr_tokens USING btree (company_id, kiosk_credential_id) WHERE (used = false);

--
-- Name: idx_attendance_records_check_in_photo; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_check_in_photo ON public.attendance_records USING btree (company_id, check_in_photo_url) WHERE (check_in_photo_url IS NOT NULL);

--
-- Name: idx_attendance_records_check_out_photo; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_check_out_photo ON public.attendance_records USING btree (company_id, check_out_photo_url) WHERE (check_out_photo_url IS NOT NULL);

--
-- Name: idx_attendance_records_company_anomalies; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_company_anomalies ON public.attendance_records USING btree (company_id, check_in_at DESC) WHERE (cardinality(anomaly_flags) > 0);

--
-- Name: idx_attendance_records_company_checkout_cookie; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_company_checkout_cookie ON public.attendance_records USING btree (company_id, check_out_cookie_id, check_out_at DESC) WHERE (check_out_cookie_id IS NOT NULL);

--
-- Name: idx_attendance_records_company_checkout_time; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_company_checkout_time ON public.attendance_records USING btree (company_id, check_out_at DESC) WHERE (check_out_cookie_id IS NOT NULL);

--
-- Name: idx_attendance_records_company_cookie_recent; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_company_cookie_recent ON public.attendance_records USING btree (company_id, check_in_cookie_id, check_in_at DESC) WHERE (check_in_cookie_id IS NOT NULL);

--
-- Name: idx_attendance_records_offsite_network; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_records_offsite_network ON public.attendance_records USING btree (company_id, check_in_at) WHERE (is_offsite_network = true);

--
-- Name: idx_attendance_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_attendance_status ON public.attendance_records USING btree (company_id, status);

--
-- Name: idx_audit_logs_action; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_action ON public.audit_logs USING btree (action);

--
-- Name: idx_audit_logs_company_action_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_company_action_created ON public.audit_logs USING btree (company_id, action, created_at DESC);

--
-- Name: idx_audit_logs_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_company_created ON public.audit_logs USING btree (company_id, created_at DESC);

--
-- Name: idx_audit_logs_company_entity_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_company_entity_created ON public.audit_logs USING btree (company_id, entity_type, created_at DESC);

--
-- Name: idx_audit_logs_date_range; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_date_range ON public.audit_logs USING btree (created_at DESC, entity_type);

--
-- Name: idx_audit_logs_entity; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_entity ON public.audit_logs USING btree (entity_type, entity_id);

--
-- Name: idx_audit_logs_payroll_item_run_new; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_payroll_item_run_new ON public.audit_logs USING btree (company_id, ((new_values ->> 'payroll_run_id'::text))) WHERE (((entity_type)::text = 'payroll_item'::text) AND ((new_values ->> 'payroll_run_id'::text) IS NOT NULL));

--
-- Name: idx_audit_logs_payroll_item_run_old; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_payroll_item_run_old ON public.audit_logs USING btree (company_id, ((old_values ->> 'payroll_run_id'::text))) WHERE (((entity_type)::text = 'payroll_item'::text) AND ((old_values ->> 'payroll_run_id'::text) IS NOT NULL));

--
-- Name: idx_audit_logs_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_audit_logs_user ON public.audit_logs USING btree (user_id);

--
-- Name: idx_background_jobs_company_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_background_jobs_company_active ON public.background_jobs USING btree (company_id) WHERE (status = ANY (ARRAY['pending'::text, 'running'::text]));

--
-- Name: idx_background_jobs_finished_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_background_jobs_finished_at ON public.background_jobs USING btree (finished_at) WHERE (finished_at IS NOT NULL);

--
-- Name: idx_background_jobs_status_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_background_jobs_status_created ON public.background_jobs USING btree (status, created_at);

--
-- Name: idx_bulk_import_sessions_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_bulk_import_sessions_company ON public.bulk_import_sessions USING btree (company_id);

--
-- Name: idx_bulk_import_sessions_expires_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_bulk_import_sessions_expires_at ON public.bulk_import_sessions USING btree (expires_at);

--
-- Name: idx_bulk_import_sessions_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_bulk_import_sessions_status ON public.bulk_import_sessions USING btree (status);

--
-- Name: idx_claims_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_company_created ON public.claims USING btree (company_id, created_at DESC, id DESC);

--
-- Name: idx_claims_company_expense_date; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_company_expense_date ON public.claims USING btree (company_id, expense_date);

--
-- Name: idx_claims_company_status_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_company_status_created ON public.claims USING btree (company_id, status, created_at DESC, id DESC);

--
-- Name: idx_claims_employee_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_employee_created ON public.claims USING btree (employee_id, created_at DESC, id DESC);

--
-- Name: idx_claims_payable; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_payable ON public.claims USING btree (company_id, employee_id, expense_date) WHERE (((status)::text = 'approved'::text) AND (payroll_run_id IS NULL));

--
-- Name: idx_claims_payroll_run; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_payroll_run ON public.claims USING btree (payroll_run_id) WHERE (payroll_run_id IS NOT NULL);

--
-- Name: idx_claims_receipt_url; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_claims_receipt_url ON public.claims USING btree (company_id, receipt_url) WHERE (receipt_url IS NOT NULL);

--
-- Name: idx_companies_name_unique; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_companies_name_unique ON public.companies USING btree (lower((name)::text));

--
-- Name: idx_company_locations_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_company_locations_company ON public.company_locations USING btree (company_id);

--
-- Name: idx_company_locations_company_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_company_locations_company_active ON public.company_locations USING btree (company_id) INCLUDE (latitude, longitude, radius_meters, name) WHERE (is_active = true);

--
-- Name: idx_company_networks_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_company_networks_active ON public.company_networks USING btree (company_id) WHERE (is_active = true);

--
-- Name: idx_company_networks_unique; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_company_networks_unique ON public.company_networks USING btree (company_id, network, prefix_len);

--
-- Name: idx_documents_category; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_category ON public.documents USING btree (category_id);

--
-- Name: idx_documents_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_company ON public.documents USING btree (company_id);

--
-- Name: idx_documents_company_active_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_company_active_created ON public.documents USING btree (company_id, created_at DESC) WHERE (deleted_at IS NULL);

--
-- Name: idx_documents_company_active_expiry; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_company_active_expiry ON public.documents USING btree (company_id, expiry_date) WHERE ((deleted_at IS NULL) AND (expiry_date IS NOT NULL));

--
-- Name: idx_documents_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_employee ON public.documents USING btree (employee_id);

--
-- Name: idx_documents_expiry; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_expiry ON public.documents USING btree (expiry_date) WHERE (expiry_date IS NOT NULL);

--
-- Name: idx_documents_file_url; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_file_url ON public.documents USING btree (company_id, file_url) WHERE (deleted_at IS NULL);

--
-- Name: idx_documents_search_trgm; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_documents_search_trgm ON public.documents USING gin (lower((((title)::text || ' '::text) || (file_name)::text)) public.gin_trgm_ops) WHERE (deleted_at IS NULL);

--
-- Name: idx_email_logs_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_company_created ON public.email_logs USING btree (company_id, created_at DESC);

--
-- Name: idx_email_logs_created_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_created_at ON public.email_logs USING btree (created_at);

--
-- Name: idx_email_logs_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_employee ON public.email_logs USING btree (company_id, employee_id);

--
-- Name: idx_email_logs_failed_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_failed_created ON public.email_logs USING btree (created_at) WHERE ((status)::text = 'failed'::text);

--
-- Name: idx_email_logs_outbox_due; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_outbox_due ON public.email_logs USING btree (next_retry_at, created_at) WHERE (((status)::text = 'pending'::text) AND (next_retry_at IS NOT NULL));

--
-- Name: idx_email_logs_outbox_unscheduled; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_outbox_unscheduled ON public.email_logs USING btree (created_at) WHERE (((status)::text = 'pending'::text) AND (next_retry_at IS NULL));

--
-- Name: idx_email_logs_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_logs_status ON public.email_logs USING btree (status);

--
-- Name: idx_email_templates_type; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_email_templates_type ON public.email_templates USING btree (company_id, letter_type);

--
-- Name: idx_employee_allowances; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_allowances ON public.employee_allowances USING btree (employee_id, is_active);

--
-- Name: idx_employee_allowances_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_allowances_company ON public.employee_allowances USING btree (company_id);

--
-- Name: idx_employee_allowances_emp_recurring; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_allowances_emp_recurring ON public.employee_allowances USING btree (employee_id, effective_from, effective_to) WHERE ((is_active = true) AND (is_recurring = true));

--
-- Name: idx_employee_attendance_devices_company_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_attendance_devices_company_status ON public.employee_attendance_devices USING btree (company_id, status, created_at DESC);

--
-- Name: idx_employee_attendance_devices_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_attendance_devices_employee ON public.employee_attendance_devices USING btree (employee_id, created_at DESC);

--
-- Name: idx_employee_attendance_devices_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_attendance_devices_user_id ON public.employee_attendance_devices USING btree (user_id);

--
-- Name: idx_employee_cp38_directives_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_cp38_directives_lookup ON public.employee_cp38_directives USING btree (company_id, tax_year, employee_id) WHERE (is_active = true);

--
-- Name: idx_employee_opening_balances_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_opening_balances_lookup ON public.employee_opening_balances USING btree (company_id, tax_year, employee_id);

--
-- Name: idx_employee_tp1_claims_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_tp1_claims_lookup ON public.employee_tp1_claims USING btree (company_id, tax_year, employee_id);

--
-- Name: idx_employee_work_schedules_company_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_work_schedules_company_id ON public.employee_work_schedules USING btree (company_id);

--
-- Name: idx_employee_work_schedules_template; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employee_work_schedules_template ON public.employee_work_schedules USING btree (shift_template_id) WHERE (shift_template_id IS NOT NULL);

--
-- Name: idx_employees_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_company ON public.employees USING btree (company_id);

--
-- Name: idx_employees_company_active_dept; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_company_active_dept ON public.employees USING btree (company_id, is_active, department) WHERE (deleted_at IS NULL);

--
-- Name: idx_employees_company_email_lower; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_company_email_lower ON public.employees USING btree (company_id, lower(btrim((email)::text))) WHERE ((deleted_at IS NULL) AND (email IS NOT NULL));

--
-- Name: idx_employees_company_email_unique; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_employees_company_email_unique ON public.employees USING btree (company_id, lower(btrim((email)::text))) WHERE ((deleted_at IS NULL) AND (email IS NOT NULL) AND (btrim((email)::text) <> ''::text));

--
-- Name: idx_employees_inactive_without_resignation; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_inactive_without_resignation ON public.employees USING btree (company_id, payroll_group_id, date_joined) WHERE ((deleted_at IS NULL) AND (is_active IS NOT TRUE) AND (date_resigned IS NULL));

--
-- Name: idx_employees_payroll_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_payroll_active ON public.employees USING btree (company_id, payroll_group_id, date_joined) WHERE ((is_active = true) AND (deleted_at IS NULL));

--
-- Name: idx_employees_payroll_group; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_payroll_group ON public.employees USING btree (payroll_group_id);

--
-- Name: idx_employees_payroll_population; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_payroll_population ON public.employees USING btree (company_id, payroll_group_id, date_joined, date_resigned) WHERE (deleted_at IS NULL);

--
-- Name: idx_employees_search_trgm; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_employees_search_trgm ON public.employees USING gin (lower((((full_name)::text || ' '::text) || (employee_number)::text)) public.gin_trgm_ops) WHERE (deleted_at IS NULL);

--
-- Name: idx_holidays_company_date; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_holidays_company_date ON public.holidays USING btree (company_id, date);

--
-- Name: idx_holidays_company_recurring_md; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_holidays_company_recurring_md ON public.holidays USING btree (company_id, ((EXTRACT(month FROM date))::integer), ((EXTRACT(day FROM date))::integer), date) WHERE (is_recurring = true);

--
-- Name: idx_kiosk_credentials_company_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_kiosk_credentials_company_active ON public.attendance_kiosk_credentials USING btree (company_id) WHERE (revoked_at IS NULL);

--
-- Name: idx_kiosk_credentials_token_hash; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_kiosk_credentials_token_hash ON public.attendance_kiosk_credentials USING btree (token_hash);

--
-- Name: idx_leave_balances_employee_year; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_balances_employee_year ON public.leave_balances USING btree (employee_id, year);

--
-- Name: idx_leave_balances_leave_type_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_balances_leave_type_id ON public.leave_balances USING btree (leave_type_id);

--
-- Name: idx_leave_balances_year_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_balances_year_employee ON public.leave_balances USING btree (year, employee_id);

--
-- Name: idx_leave_requests_approved_dates; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_requests_approved_dates ON public.leave_requests USING btree (employee_id, start_date, end_date) WHERE ((status)::text = 'approved'::text);

--
-- Name: idx_leave_requests_attachment_url; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_requests_attachment_url ON public.leave_requests USING btree (company_id, attachment_url) WHERE (attachment_url IS NOT NULL);

--
-- Name: idx_leave_requests_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_requests_company_created ON public.leave_requests USING btree (company_id, created_at DESC, id DESC);

--
-- Name: idx_leave_requests_company_status_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_requests_company_status_created ON public.leave_requests USING btree (company_id, status, created_at DESC, id DESC);

--
-- Name: idx_leave_requests_emp_active_dates; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_requests_emp_active_dates ON public.leave_requests USING btree (employee_id, start_date, end_date) WHERE ((status)::text = ANY (ARRAY[('pending'::character varying)::text, ('approved'::character varying)::text]));

--
-- Name: idx_leave_requests_employee_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_leave_requests_employee_created ON public.leave_requests USING btree (employee_id, created_at DESC, id DESC);

--
-- Name: idx_lindung_24h_rates_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_lindung_24h_rates_lookup ON public.lindung_24h_rates USING btree (rule_set_id, effective_from DESC, wage_from, wage_to);

--
-- Name: idx_mfa_challenges_expires_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_mfa_challenges_expires_at ON public.mfa_challenges USING btree (expires_at);

--
-- Name: idx_mfa_challenges_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_mfa_challenges_user_id ON public.mfa_challenges USING btree (user_id);

--
-- Name: idx_notifications_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_notifications_company ON public.notifications USING btree (company_id);

--
-- Name: idx_notifications_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_notifications_created ON public.notifications USING btree (created_at DESC);

--
-- Name: idx_notifications_unread_recent; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_notifications_unread_recent ON public.notifications USING btree (user_id, created_at DESC) WHERE (is_read = false);

--
-- Name: idx_notifications_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_notifications_user ON public.notifications USING btree (user_id, is_read);

--
-- Name: idx_notifications_user_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_notifications_user_company_created ON public.notifications USING btree (user_id, company_id, created_at DESC);

--
-- Name: idx_notifications_user_company_unread; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_notifications_user_company_unread ON public.notifications USING btree (user_id, company_id) WHERE (is_read = false);

--
-- Name: idx_oauth2_accounts_user_provider; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_oauth2_accounts_user_provider ON public.oauth2_accounts USING btree (user_id, provider);

--
-- Name: idx_oauth2_states_expires; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_oauth2_states_expires ON public.oauth2_states USING btree (expires_at);

--
-- Name: idx_opening_balance_batches_company_year; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_opening_balance_batches_company_year ON public.payroll_opening_balance_batches USING btree (company_id, tax_year DESC, imported_at DESC);

--
-- Name: idx_overtime_applications_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_applications_employee ON public.overtime_applications USING btree (employee_id, status);

--
-- Name: idx_overtime_applications_payable; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_applications_payable ON public.overtime_applications USING btree (company_id, employee_id, ot_date) WHERE (((status)::text = 'approved'::text) AND (payroll_run_id IS NULL));

--
-- Name: idx_overtime_applications_payroll_run; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_applications_payroll_run ON public.overtime_applications USING btree (payroll_run_id) WHERE (payroll_run_id IS NOT NULL);

--
-- Name: idx_overtime_approved_payroll; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_approved_payroll ON public.overtime_applications USING btree (employee_id, ot_date) INCLUDE (ot_type, hours) WHERE ((status)::text = 'approved'::text);

--
-- Name: idx_overtime_company_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_company_created ON public.overtime_applications USING btree (company_id, created_at DESC, id DESC);

--
-- Name: idx_overtime_company_status_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_company_status_created ON public.overtime_applications USING btree (company_id, status, created_at DESC, id DESC);

--
-- Name: idx_overtime_emp_active_date; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_emp_active_date ON public.overtime_applications USING btree (employee_id, ot_date) WHERE ((status)::text <> ALL (ARRAY[('rejected'::character varying)::text, ('cancelled'::character varying)::text]));

--
-- Name: idx_overtime_employee_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_overtime_employee_created ON public.overtime_applications USING btree (employee_id, created_at DESC);

--
-- Name: idx_passkey_challenges_email; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_passkey_challenges_email ON public.passkey_challenges USING btree (email);

--
-- Name: idx_passkey_challenges_expires_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_passkey_challenges_expires_at ON public.passkey_challenges USING btree (expires_at);

--
-- Name: idx_passkey_challenges_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_passkey_challenges_user ON public.passkey_challenges USING btree (user_id);

--
-- Name: idx_passkey_credentials_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_passkey_credentials_user ON public.passkey_credentials USING btree (user_id);

--
-- Name: idx_password_reset_requests_requested_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_password_reset_requests_requested_at ON public.password_reset_requests USING btree (requested_at);

--
-- Name: idx_password_reset_requests_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_password_reset_requests_status ON public.password_reset_requests USING btree (status);

--
-- Name: idx_password_reset_requests_token; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_password_reset_requests_token ON public.password_reset_requests USING btree (reset_token_hash);

--
-- Name: idx_password_reset_requests_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_password_reset_requests_user ON public.password_reset_requests USING btree (user_id);

--
-- Name: idx_payroll_entries; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries ON public.payroll_entries USING btree (employee_id, period_year, period_month);

--
-- Name: idx_payroll_entries_company_period_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries_company_period_created ON public.payroll_entries USING btree (company_id, period_year DESC, period_month DESC, created_at DESC);

--
-- Name: idx_payroll_entries_company_unprocessed; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries_company_unprocessed ON public.payroll_entries USING btree (company_id, period_year, period_month) WHERE (is_processed = false);

--
-- Name: idx_payroll_entries_emp_period_unprocessed; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries_emp_period_unprocessed ON public.payroll_entries USING btree (employee_id, period_year, period_month) WHERE (is_processed = false);

--
-- Name: idx_payroll_entries_leave_req; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries_leave_req ON public.payroll_entries USING btree (leave_request_id) WHERE (leave_request_id IS NOT NULL);

--
-- Name: idx_payroll_entries_overtime_app; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries_overtime_app ON public.payroll_entries USING btree (overtime_application_id) WHERE (overtime_application_id IS NOT NULL);

--
-- Name: idx_payroll_entries_run_pending; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_entries_run_pending ON public.payroll_entries USING btree (payroll_run_id) WHERE (payroll_run_id IS NOT NULL);

--
-- Name: idx_payroll_item_details_item_sort; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_item_details_item_sort ON public.payroll_item_details USING btree (payroll_item_id, category DESC, is_statutory, id);

--
-- Name: idx_payroll_items_employee_run; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_items_employee_run ON public.payroll_items USING btree (employee_id, payroll_run_id);

--
-- Name: idx_payroll_items_run_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_items_run_created ON public.payroll_items USING btree (payroll_run_id, created_at, id);

--
-- Name: idx_payroll_runs_company_active_dates; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_runs_company_active_dates ON public.payroll_runs USING btree (company_id, period_start, period_end) WHERE (status = ANY (ARRAY['pending_approval'::public.payroll_status, 'approved'::public.payroll_status, 'paid'::public.payroll_status]));

--
-- Name: idx_payroll_runs_company_awaiting; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_runs_company_awaiting ON public.payroll_runs USING btree (company_id, period_year DESC, period_month DESC) WHERE (status = ANY (ARRAY['processed'::public.payroll_status, 'pending_approval'::public.payroll_status, 'approved'::public.payroll_status]));

--
-- Name: idx_payroll_runs_company_contribution; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_runs_company_contribution ON public.payroll_runs USING btree (company_id, contribution_year, contribution_month) WHERE (status = ANY (ARRAY['approved'::public.payroll_status, 'paid'::public.payroll_status]));

--
-- Name: idx_payroll_runs_company_period; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_runs_company_period ON public.payroll_runs USING btree (company_id, period_year DESC, period_month DESC, created_at DESC);

--
-- Name: idx_payroll_runs_company_tax_year; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_payroll_runs_company_tax_year ON public.payroll_runs USING btree (company_id, tax_year, period_year, period_month) WHERE (status = ANY (ARRAY['processed'::public.payroll_status, 'pending_approval'::public.payroll_status, 'approved'::public.payroll_status, 'paid'::public.payroll_status]));

--
-- Name: idx_push_outbox_company_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_company_id ON public.push_outbox USING btree (company_id);

--
-- Name: idx_push_outbox_created_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_created_at ON public.push_outbox USING btree (created_at);

--
-- Name: idx_push_outbox_failed_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_failed_created ON public.push_outbox USING btree (created_at) WHERE ((status)::text = 'failed'::text);

--
-- Name: idx_push_outbox_pending; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_pending ON public.push_outbox USING btree (next_retry_at, created_at) WHERE ((status)::text = 'pending'::text);

--
-- Name: idx_push_outbox_pending_user_retry; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_pending_user_retry ON public.push_outbox USING btree (user_id, next_retry_at, created_at) WHERE ((status)::text = 'pending'::text);

--
-- Name: idx_push_outbox_subscription_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_subscription_id ON public.push_outbox USING btree (subscription_id);

--
-- Name: idx_push_outbox_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_outbox_user_id ON public.push_outbox USING btree (user_id);

--
-- Name: idx_push_subscriptions_company_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_subscriptions_company_id ON public.push_subscriptions USING btree (company_id);

--
-- Name: idx_push_subscriptions_endpoint; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_push_subscriptions_endpoint ON public.push_subscriptions USING btree (endpoint);

--
-- Name: idx_push_subscriptions_last_seen_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_subscriptions_last_seen_at ON public.push_subscriptions USING btree (last_seen_at);

--
-- Name: idx_push_subscriptions_revoked_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_subscriptions_revoked_at ON public.push_subscriptions USING btree (revoked_at) WHERE (revoked_at IS NOT NULL);

--
-- Name: idx_push_subscriptions_session_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_subscriptions_session_active ON public.push_subscriptions USING btree (session_id) WHERE ((revoked_at IS NULL) AND (session_id IS NOT NULL));

--
-- Name: idx_push_subscriptions_session_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_subscriptions_session_id ON public.push_subscriptions USING btree (session_id);

--
-- Name: idx_push_subscriptions_user_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_push_subscriptions_user_active ON public.push_subscriptions USING btree (user_id) WHERE (revoked_at IS NULL);

--
-- Name: idx_qr_tokens_company_expires; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_qr_tokens_company_expires ON public.attendance_qr_tokens USING btree (company_id, expires_at);

--
-- Name: idx_refresh_tokens_created_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_refresh_tokens_created_at ON public.refresh_tokens USING btree (created_at);

--
-- Name: idx_refresh_tokens_session; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_refresh_tokens_session ON public.refresh_tokens USING btree (session_id);

--
-- Name: idx_refresh_tokens_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_refresh_tokens_user ON public.refresh_tokens USING btree (user_id);

--
-- Name: idx_salary_history_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_salary_history_company ON public.salary_history USING btree (company_id);

--
-- Name: idx_salary_history_emp_effective; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_salary_history_emp_effective ON public.salary_history USING btree (employee_id, effective_date DESC, created_at DESC);

--
-- Name: idx_statutory_rule_sets_verified_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_statutory_rule_sets_verified_lookup ON public.statutory_rule_sets USING btree (rule_code, effective_from DESC, effective_to) WHERE (status = 'verified'::text);

--
-- Name: idx_team_members_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_team_members_employee ON public.team_members USING btree (employee_id);

--
-- Name: idx_tp3_records_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_tp3_records_company ON public.tp3_records USING btree (company_id);

--
-- Name: idx_uploaded_files_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_uploaded_files_company ON public.uploaded_files USING btree (company_id);

--
-- Name: idx_uploaded_files_company_uploader; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_uploaded_files_company_uploader ON public.uploaded_files USING btree (company_id, uploaded_by);

--
-- Name: idx_uploaded_files_created_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_uploaded_files_created_at ON public.uploaded_files USING btree (created_at);

--
-- Name: idx_user_companies_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_companies_company ON public.user_companies USING btree (company_id);

--
-- Name: idx_user_group_members_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_group_members_user ON public.user_group_members USING btree (user_id);

--
-- Name: idx_user_groups_company_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_groups_company_active ON public.user_groups USING btree (company_id) WHERE (is_active = true);

--
-- Name: idx_user_sessions_last_seen_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_sessions_last_seen_at ON public.user_sessions USING btree (last_seen_at);

--
-- Name: idx_user_sessions_revoked_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_sessions_revoked_at ON public.user_sessions USING btree (revoked_at) WHERE (revoked_at IS NOT NULL);

--
-- Name: idx_user_sessions_user_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_sessions_user_active ON public.user_sessions USING btree (user_id, revoked_at, expires_at);

--
-- Name: idx_user_totp_backup_codes_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_totp_backup_codes_lookup ON public.user_totp_backup_codes USING btree (user_id, code_lookup_hash) WHERE ((used_at IS NULL) AND (code_lookup_hash IS NOT NULL));

--
-- Name: idx_user_totp_backup_codes_user; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_user_totp_backup_codes_user ON public.user_totp_backup_codes USING btree (user_id);

--
-- Name: idx_users_active_created; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_users_active_created ON public.users USING btree (created_at DESC) WHERE (deleted_at IS NULL);

--
-- Name: idx_users_company_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_users_company_active ON public.users USING btree (company_id, created_at DESC) WHERE ((is_active = true) AND (deleted_at IS NULL));

--
-- Name: idx_users_employee_all; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_users_employee_all ON public.users USING btree (employee_id) WHERE (employee_id IS NOT NULL);

--
-- Name: idx_users_roles_gin; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_users_roles_gin ON public.users USING gin (roles);

--
-- Name: idx_users_search_trgm; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_users_search_trgm ON public.users USING gin (lower((((full_name)::text || ' '::text) || (email)::text)) public.gin_trgm_ops) WHERE (deleted_at IS NULL);

--
-- Name: idx_work_schedules_company; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idx_work_schedules_company ON public.company_work_schedules USING btree (company_id);

--
-- Name: idx_work_schedules_default; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX idx_work_schedules_default ON public.company_work_schedules USING btree (company_id) INCLUDE (timezone, start_time, end_time, grace_minutes, unpaid_break_minutes) WHERE (is_default = true);

--
-- Name: leave_types_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX leave_types_id_company_key ON public.leave_types USING btree (id, company_id);

--
-- Name: merit_entries_company_date_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX merit_entries_company_date_idx ON public.merit_entries USING btree (company_id, occurred_on);

--
-- Name: merit_entries_company_employee_date_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX merit_entries_company_employee_date_idx ON public.merit_entries USING btree (company_id, employee_id, occurred_on);

--
-- Name: merit_items_company_department_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX merit_items_company_department_idx ON public.merit_items USING btree (company_id, department, sort_order);

--
-- Name: merit_items_company_template_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX merit_items_company_template_key ON public.merit_items USING btree (company_id, template_key) WHERE (template_key IS NOT NULL);

--
-- Name: passkey_credentials_credential_id_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX passkey_credentials_credential_id_key ON public.passkey_credentials USING btree (credential_id);

--
-- Name: payroll_groups_company_name_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX payroll_groups_company_name_key ON public.payroll_groups USING btree (company_id, lower(btrim((name)::text)));

--
-- Name: payroll_groups_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX payroll_groups_id_company_key ON public.payroll_groups USING btree (id, company_id);

--
-- Name: payroll_opening_balance_batches_one_reconciled; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX payroll_opening_balance_batches_one_reconciled ON public.payroll_opening_balance_batches USING btree (company_id, tax_year) WHERE (status = 'reconciled'::text);

--
-- Name: payroll_runs_id_company_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX payroll_runs_id_company_key ON public.payroll_runs USING btree (id, company_id);

--
-- Name: payroll_runs_one_active_period; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX payroll_runs_one_active_period ON public.payroll_runs USING btree (company_id, payroll_group_id, period_year, period_month) WHERE (status <> 'cancelled'::public.payroll_status);

--
-- Name: pcb_brackets_natural_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX pcb_brackets_natural_key ON public.pcb_brackets USING btree (rule_set_id, effective_year, chargeable_income_from, chargeable_income_to) NULLS NOT DISTINCT;

--
-- Name: pcb_reliefs_natural_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX pcb_reliefs_natural_key ON public.pcb_reliefs USING btree (rule_set_id, effective_year, relief_type) NULLS NOT DISTINCT;

--
-- Name: shift_templates_company_name_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX shift_templates_company_name_key ON public.shift_templates USING btree (company_id, lower((name)::text));

--
-- Name: socso_rates_natural_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX socso_rates_natural_key ON public.socso_rates USING btree (rule_set_id, effective_from, wage_from, wage_to) NULLS NOT DISTINCT;

--
-- Name: users_email_normalized_key; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX users_email_normalized_key ON public.users USING btree (lower(btrim((email)::text)));

--
-- Name: users_one_active_account_per_employee; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX users_one_active_account_per_employee ON public.users USING btree (employee_id) WHERE ((employee_id IS NOT NULL) AND (deleted_at IS NULL));

--
-- Name: attendance_tenant_state_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.attendance_tenant_state_stats (dependencies, mcv) ON company_id, check_in_at, status FROM public.attendance_records;

--
-- Name: claims_tenant_status_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.claims_tenant_status_stats (dependencies, mcv) ON employee_id, company_id, status, payroll_run_id FROM public.claims;

--
-- Name: employees_tenant_state_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.employees_tenant_state_stats (dependencies, mcv) ON company_id, payroll_group_id, is_active, deleted_at FROM public.employees;

--
-- Name: leave_requests_tenant_status_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.leave_requests_tenant_status_stats (dependencies, mcv) ON employee_id, company_id, status FROM public.leave_requests;

--
-- Name: notifications_user_company_read_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.notifications_user_company_read_stats (dependencies, mcv) ON user_id, company_id, is_read FROM public.notifications;

--
-- Name: overtime_tenant_status_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.overtime_tenant_status_stats (dependencies, mcv) ON employee_id, company_id, status FROM public.overtime_applications;

--
-- Name: payroll_entries_tenant_period_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.payroll_entries_tenant_period_stats (dependencies, mcv) ON employee_id, company_id, period_year, period_month, is_processed FROM public.payroll_entries;

--
-- Name: payroll_runs_tenant_period_stats; Type: STATISTICS; Schema: public; Owner: -
--

CREATE STATISTICS public.payroll_runs_tenant_period_stats (dependencies, mcv) ON company_id, payroll_group_id, period_year, period_month, status FROM public.payroll_runs;

--
-- Name: attendance_device_challenges attendance_device_challenges_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_device_challenges_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_device_challenges FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_kiosk_credentials attendance_kiosk_credentials_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_kiosk_credentials_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_kiosk_credentials FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_network_dismissals attendance_network_dismissals_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_network_dismissals_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_network_dismissals FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_network_observations attendance_network_observations_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_network_observations_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_network_observations FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_personal_qr_tokens attendance_personal_qr_tokens_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_personal_qr_tokens_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_personal_qr_tokens FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_qr_token_claims attendance_qr_token_claims_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_qr_token_claims_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_qr_token_claims FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_qr_tokens attendance_qr_tokens_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_qr_tokens_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_qr_tokens FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_records attendance_records_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER attendance_records_company_immutable_trigger BEFORE UPDATE OF company_id ON public.attendance_records FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: audit_logs audit_logs_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER audit_logs_company_immutable_trigger BEFORE UPDATE OF company_id ON public.audit_logs FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: background_jobs background_jobs_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER background_jobs_company_immutable_trigger BEFORE UPDATE OF company_id ON public.background_jobs FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: bulk_import_sessions bulk_import_sessions_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER bulk_import_sessions_company_immutable_trigger BEFORE UPDATE OF company_id ON public.bulk_import_sessions FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: claims claims_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER claims_company_immutable_trigger BEFORE UPDATE OF company_id ON public.claims FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: companies companies_timezone_valid; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER companies_timezone_valid BEFORE INSERT OR UPDATE OF timezone ON public.companies FOR EACH ROW EXECUTE FUNCTION public.assert_valid_timezone();

--
-- Name: company_locations company_locations_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER company_locations_company_immutable_trigger BEFORE UPDATE OF company_id ON public.company_locations FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: company_networks company_networks_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER company_networks_company_immutable_trigger BEFORE UPDATE OF company_id ON public.company_networks FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: company_settings company_settings_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER company_settings_company_immutable_trigger BEFORE UPDATE OF company_id ON public.company_settings FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: company_work_schedules company_work_schedules_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER company_work_schedules_company_immutable_trigger BEFORE UPDATE OF company_id ON public.company_work_schedules FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: company_work_schedules company_work_schedules_timezone_valid; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER company_work_schedules_timezone_valid BEFORE INSERT OR UPDATE OF timezone ON public.company_work_schedules FOR EACH ROW EXECUTE FUNCTION public.assert_valid_timezone();

--
-- Name: document_categories document_categories_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER document_categories_company_immutable_trigger BEFORE UPDATE OF company_id ON public.document_categories FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: documents documents_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER documents_company_immutable_trigger BEFORE UPDATE OF company_id ON public.documents FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: email_logs email_logs_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER email_logs_company_immutable_trigger BEFORE UPDATE OF company_id ON public.email_logs FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: email_templates email_templates_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER email_templates_company_immutable_trigger BEFORE UPDATE OF company_id ON public.email_templates FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_allowances employee_allowances_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_allowances_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_allowances FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_attendance_devices employee_attendance_devices_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_attendance_devices_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_attendance_devices FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_cp38_directives employee_cp38_directives_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_cp38_directives_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_cp38_directives FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_dated_shifts employee_dated_shifts_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_dated_shifts_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_dated_shifts FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_opening_balances employee_opening_balances_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_opening_balances_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_opening_balances FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_shift_off_days employee_shift_off_days_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_shift_off_days_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_shift_off_days FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_tp1_claims employee_tp1_claims_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_tp1_claims_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_tp1_claims FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employee_work_schedules employee_work_schedules_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employee_work_schedules_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employee_work_schedules FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: employees employees_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER employees_company_immutable_trigger BEFORE UPDATE OF company_id ON public.employees FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: holidays holidays_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER holidays_company_immutable_trigger BEFORE UPDATE OF company_id ON public.holidays FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: leave_balances leave_balances_same_company_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER leave_balances_same_company_trigger BEFORE INSERT OR UPDATE ON public.leave_balances FOR EACH ROW EXECUTE FUNCTION public.enforce_leave_balance_company();

--
-- Name: leave_requests leave_requests_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER leave_requests_company_immutable_trigger BEFORE UPDATE OF company_id ON public.leave_requests FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: leave_types leave_types_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER leave_types_company_immutable_trigger BEFORE UPDATE OF company_id ON public.leave_types FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: merit_entries merit_entries_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER merit_entries_company_immutable_trigger BEFORE UPDATE OF company_id ON public.merit_entries FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: merit_entries merit_entries_same_company_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER merit_entries_same_company_trigger BEFORE INSERT OR UPDATE ON public.merit_entries FOR EACH ROW EXECUTE FUNCTION public.enforce_merit_entry_same_company();

--
-- Name: merit_items merit_items_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER merit_items_company_immutable_trigger BEFORE UPDATE OF company_id ON public.merit_items FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: notifications notifications_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER notifications_company_immutable_trigger BEFORE UPDATE OF company_id ON public.notifications FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: overtime_applications overtime_applications_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER overtime_applications_company_immutable_trigger BEFORE UPDATE OF company_id ON public.overtime_applications FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: payroll_entries payroll_entries_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER payroll_entries_company_immutable_trigger BEFORE UPDATE OF company_id ON public.payroll_entries FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: payroll_groups payroll_groups_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER payroll_groups_company_immutable_trigger BEFORE UPDATE OF company_id ON public.payroll_groups FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: payroll_items payroll_items_same_company_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER payroll_items_same_company_trigger BEFORE INSERT OR UPDATE ON public.payroll_items FOR EACH ROW EXECUTE FUNCTION public.enforce_payroll_item_company();

--
-- Name: payroll_opening_balance_batches payroll_opening_balance_batches_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER payroll_opening_balance_batches_company_immutable_trigger BEFORE UPDATE OF company_id ON public.payroll_opening_balance_batches FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: payroll_runs payroll_runs_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER payroll_runs_company_immutable_trigger BEFORE UPDATE OF company_id ON public.payroll_runs FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: payroll_runs payroll_runs_default_period_dimensions_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER payroll_runs_default_period_dimensions_trigger BEFORE INSERT ON public.payroll_runs FOR EACH ROW EXECUTE FUNCTION public.payroll_runs_default_period_dimensions();

--
-- Name: push_outbox push_outbox_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER push_outbox_company_immutable_trigger BEFORE UPDATE OF company_id ON public.push_outbox FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: salary_history salary_history_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER salary_history_company_immutable_trigger BEFORE UPDATE OF company_id ON public.salary_history FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: shift_templates shift_templates_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER shift_templates_company_immutable_trigger BEFORE UPDATE OF company_id ON public.shift_templates FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: team_members team_members_same_company_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER team_members_same_company_trigger BEFORE INSERT OR UPDATE ON public.team_members FOR EACH ROW EXECUTE FUNCTION public.enforce_team_member_company();

--
-- Name: teams teams_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER teams_company_immutable_trigger BEFORE UPDATE OF company_id ON public.teams FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: tp3_records tp3_records_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER tp3_records_company_immutable_trigger BEFORE UPDATE OF company_id ON public.tp3_records FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: uploaded_files uploaded_files_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER uploaded_files_company_immutable_trigger BEFORE UPDATE OF company_id ON public.uploaded_files FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: user_companies user_companies_cleanup_dependents_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER user_companies_cleanup_dependents_trigger AFTER DELETE ON public.user_companies FOR EACH ROW EXECUTE FUNCTION public.cleanup_user_company_dependents();

--
-- Name: user_group_members user_group_members_same_company_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER user_group_members_same_company_trigger BEFORE INSERT OR UPDATE ON public.user_group_members FOR EACH ROW EXECUTE FUNCTION public.enforce_user_group_member_company();

--
-- Name: user_groups user_groups_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER user_groups_company_immutable_trigger BEFORE UPDATE OF company_id ON public.user_groups FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: working_day_config working_day_config_company_immutable_trigger; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER working_day_config_company_immutable_trigger BEFORE UPDATE OF company_id ON public.working_day_config FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

--
-- Name: attendance_device_challenges attendance_device_challenges_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_device_challenges
    ADD CONSTRAINT attendance_device_challenges_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_device_challenges attendance_device_challenges_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_device_challenges
    ADD CONSTRAINT attendance_device_challenges_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_device_challenges attendance_device_challenges_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_device_challenges
    ADD CONSTRAINT attendance_device_challenges_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: attendance_kiosk_credentials attendance_kiosk_credentials_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_kiosk_credentials
    ADD CONSTRAINT attendance_kiosk_credentials_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_kiosk_credentials attendance_kiosk_credentials_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_kiosk_credentials
    ADD CONSTRAINT attendance_kiosk_credentials_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: attendance_network_dismissals attendance_network_dismissals_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_network_dismissals
    ADD CONSTRAINT attendance_network_dismissals_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_network_dismissals attendance_network_dismissals_dismissed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_network_dismissals
    ADD CONSTRAINT attendance_network_dismissals_dismissed_by_fkey FOREIGN KEY (dismissed_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: attendance_network_observations attendance_network_observations_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_network_observations
    ADD CONSTRAINT attendance_network_observations_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_network_observations attendance_network_observations_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_network_observations
    ADD CONSTRAINT attendance_network_observations_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_personal_qr_tokens attendance_personal_qr_tokens_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_personal_qr_tokens
    ADD CONSTRAINT attendance_personal_qr_tokens_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_personal_qr_tokens attendance_personal_qr_tokens_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_personal_qr_tokens
    ADD CONSTRAINT attendance_personal_qr_tokens_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_personal_qr_tokens attendance_personal_qr_tokens_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_personal_qr_tokens
    ADD CONSTRAINT attendance_personal_qr_tokens_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: attendance_qr_token_claims attendance_qr_token_claims_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_token_claims
    ADD CONSTRAINT attendance_qr_token_claims_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_qr_token_claims attendance_qr_token_claims_employee_company_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_token_claims
    ADD CONSTRAINT attendance_qr_token_claims_employee_company_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_qr_token_claims attendance_qr_token_claims_token_company_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_token_claims
    ADD CONSTRAINT attendance_qr_token_claims_token_company_fkey FOREIGN KEY (token_id, company_id) REFERENCES public.attendance_qr_tokens(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_qr_tokens attendance_qr_tokens_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_tokens
    ADD CONSTRAINT attendance_qr_tokens_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_qr_tokens attendance_qr_tokens_kiosk_credential_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_qr_tokens
    ADD CONSTRAINT attendance_qr_tokens_kiosk_credential_tenant_fkey FOREIGN KEY (kiosk_credential_id, company_id) REFERENCES public.attendance_kiosk_credentials(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_records attendance_records_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_records
    ADD CONSTRAINT attendance_records_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: attendance_records attendance_records_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_records
    ADD CONSTRAINT attendance_records_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: attendance_records attendance_records_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_records
    ADD CONSTRAINT attendance_records_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: attendance_records attendance_records_qr_token_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attendance_records
    ADD CONSTRAINT attendance_records_qr_token_tenant_fkey FOREIGN KEY (qr_token_id, company_id) REFERENCES public.attendance_qr_tokens(id, company_id);

--
-- Name: audit_logs audit_logs_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_logs
    ADD CONSTRAINT audit_logs_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: audit_logs audit_logs_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_logs
    ADD CONSTRAINT audit_logs_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: background_jobs background_jobs_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.background_jobs
    ADD CONSTRAINT background_jobs_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: background_jobs background_jobs_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.background_jobs
    ADD CONSTRAINT background_jobs_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: bulk_import_sessions bulk_import_sessions_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bulk_import_sessions
    ADD CONSTRAINT bulk_import_sessions_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: bulk_import_sessions bulk_import_sessions_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bulk_import_sessions
    ADD CONSTRAINT bulk_import_sessions_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: claims claims_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: claims claims_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: claims claims_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: claims claims_reviewed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_reviewed_by_fkey FOREIGN KEY (reviewed_by) REFERENCES public.users(id);

--
-- Name: claims claims_run_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_run_tenant_fkey FOREIGN KEY (payroll_run_id, company_id) REFERENCES public.payroll_runs(id, company_id);

--
-- Name: claims claims_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.claims
    ADD CONSTRAINT claims_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: company_locations company_locations_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_locations
    ADD CONSTRAINT company_locations_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: company_networks company_networks_approved_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_networks
    ADD CONSTRAINT company_networks_approved_by_fkey FOREIGN KEY (approved_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: company_networks company_networks_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_networks
    ADD CONSTRAINT company_networks_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: company_settings company_settings_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_settings
    ADD CONSTRAINT company_settings_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: company_work_schedules company_work_schedules_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.company_work_schedules
    ADD CONSTRAINT company_work_schedules_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: document_categories document_categories_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.document_categories
    ADD CONSTRAINT document_categories_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: documents documents_category_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.documents
    ADD CONSTRAINT documents_category_tenant_fkey FOREIGN KEY (category_id, company_id) REFERENCES public.document_categories(id, company_id);

--
-- Name: documents documents_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.documents
    ADD CONSTRAINT documents_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: documents documents_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.documents
    ADD CONSTRAINT documents_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: eis_rates eis_rates_rule_set_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.eis_rates
    ADD CONSTRAINT eis_rates_rule_set_id_fkey FOREIGN KEY (rule_set_id) REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT;

--
-- Name: email_logs email_logs_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_logs
    ADD CONSTRAINT email_logs_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: email_logs email_logs_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_logs
    ADD CONSTRAINT email_logs_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: email_logs email_logs_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_logs
    ADD CONSTRAINT email_logs_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE SET NULL (employee_id);

--
-- Name: email_logs email_logs_template_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_logs
    ADD CONSTRAINT email_logs_template_tenant_fkey FOREIGN KEY (template_id, company_id) REFERENCES public.email_templates(id, company_id) ON DELETE SET NULL (template_id);

--
-- Name: email_templates email_templates_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_templates
    ADD CONSTRAINT email_templates_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: email_templates email_templates_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_templates
    ADD CONSTRAINT email_templates_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: email_templates email_templates_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.email_templates
    ADD CONSTRAINT email_templates_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id);

--
-- Name: employee_allowances employee_allowances_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_allowances
    ADD CONSTRAINT employee_allowances_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: employee_attendance_devices employee_attendance_devices_approved_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_attendance_devices
    ADD CONSTRAINT employee_attendance_devices_approved_by_fkey FOREIGN KEY (approved_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_attendance_devices employee_attendance_devices_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_attendance_devices
    ADD CONSTRAINT employee_attendance_devices_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: employee_attendance_devices employee_attendance_devices_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_attendance_devices
    ADD CONSTRAINT employee_attendance_devices_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: employee_attendance_devices employee_attendance_devices_revoked_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_attendance_devices
    ADD CONSTRAINT employee_attendance_devices_revoked_by_fkey FOREIGN KEY (revoked_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_attendance_devices employee_attendance_devices_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_attendance_devices
    ADD CONSTRAINT employee_attendance_devices_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: employee_cp38_directives employee_cp38_directives_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_cp38_directives
    ADD CONSTRAINT employee_cp38_directives_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_cp38_directives employee_cp38_directives_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_cp38_directives
    ADD CONSTRAINT employee_cp38_directives_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE RESTRICT;

--
-- Name: employee_dated_shifts employee_dated_shifts_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_dated_shifts
    ADD CONSTRAINT employee_dated_shifts_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_dated_shifts employee_dated_shifts_employee_id_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_dated_shifts
    ADD CONSTRAINT employee_dated_shifts_employee_id_company_id_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: employee_dated_shifts employee_dated_shifts_shift_template_id_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_dated_shifts
    ADD CONSTRAINT employee_dated_shifts_shift_template_id_company_id_fkey FOREIGN KEY (shift_template_id, company_id) REFERENCES public.shift_templates(id, company_id) ON DELETE SET NULL (shift_template_id);

--
-- Name: employee_opening_balances employee_opening_balances_batch_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_opening_balances
    ADD CONSTRAINT employee_opening_balances_batch_tenant_fkey FOREIGN KEY (batch_id, company_id) REFERENCES public.payroll_opening_balance_batches(id, company_id) ON DELETE CASCADE;

--
-- Name: employee_opening_balances employee_opening_balances_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_opening_balances
    ADD CONSTRAINT employee_opening_balances_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE RESTRICT;

--
-- Name: employee_shift_off_days employee_shift_off_days_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_shift_off_days
    ADD CONSTRAINT employee_shift_off_days_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: employee_shift_off_days employee_shift_off_days_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_shift_off_days
    ADD CONSTRAINT employee_shift_off_days_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_shift_off_days employee_shift_off_days_employee_company_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_shift_off_days
    ADD CONSTRAINT employee_shift_off_days_employee_company_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: employee_tp1_claims employee_tp1_claims_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_tp1_claims
    ADD CONSTRAINT employee_tp1_claims_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_tp1_claims employee_tp1_claims_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_tp1_claims
    ADD CONSTRAINT employee_tp1_claims_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE RESTRICT;

--
-- Name: employee_work_schedules employee_work_schedules_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: employee_work_schedules employee_work_schedules_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: employee_work_schedules employee_work_schedules_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: employee_work_schedules employee_work_schedules_template_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employee_work_schedules
    ADD CONSTRAINT employee_work_schedules_template_fkey FOREIGN KEY (shift_template_id, company_id) REFERENCES public.shift_templates(id, company_id) ON DELETE SET NULL (shift_template_id);

--
-- Name: employees employees_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employees
    ADD CONSTRAINT employees_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: employees employees_payroll_group_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.employees
    ADD CONSTRAINT employees_payroll_group_tenant_fkey FOREIGN KEY (payroll_group_id, company_id) REFERENCES public.payroll_groups(id, company_id);

--
-- Name: epf_rates epf_rates_rule_set_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.epf_rates
    ADD CONSTRAINT epf_rates_rule_set_id_fkey FOREIGN KEY (rule_set_id) REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT;

--
-- Name: holidays holidays_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.holidays
    ADD CONSTRAINT holidays_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: holidays holidays_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.holidays
    ADD CONSTRAINT holidays_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: holidays holidays_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.holidays
    ADD CONSTRAINT holidays_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id);

--
-- Name: leave_balances leave_balances_employee_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_balances
    ADD CONSTRAINT leave_balances_employee_id_fkey FOREIGN KEY (employee_id) REFERENCES public.employees(id);

--
-- Name: leave_balances leave_balances_leave_type_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_balances
    ADD CONSTRAINT leave_balances_leave_type_id_fkey FOREIGN KEY (leave_type_id) REFERENCES public.leave_types(id);

--
-- Name: leave_requests leave_requests_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: leave_requests leave_requests_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: leave_requests leave_requests_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: leave_requests leave_requests_reviewed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_reviewed_by_fkey FOREIGN KEY (reviewed_by) REFERENCES public.users(id);

--
-- Name: leave_requests leave_requests_type_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_type_tenant_fkey FOREIGN KEY (leave_type_id, company_id) REFERENCES public.leave_types(id, company_id);

--
-- Name: leave_requests leave_requests_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_requests
    ADD CONSTRAINT leave_requests_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: leave_types leave_types_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.leave_types
    ADD CONSTRAINT leave_types_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: lindung_24h_rates lindung_24h_rates_rule_set_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.lindung_24h_rates
    ADD CONSTRAINT lindung_24h_rates_rule_set_id_fkey FOREIGN KEY (rule_set_id) REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT;

--
-- Name: merit_entries merit_entries_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_entries
    ADD CONSTRAINT merit_entries_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: merit_entries merit_entries_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_entries
    ADD CONSTRAINT merit_entries_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE;

--
-- Name: merit_entries merit_entries_item_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_entries
    ADD CONSTRAINT merit_entries_item_tenant_fkey FOREIGN KEY (item_id, company_id) REFERENCES public.merit_items(id, company_id) ON DELETE RESTRICT;

--
-- Name: merit_entries merit_entries_recorded_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_entries
    ADD CONSTRAINT merit_entries_recorded_by_fkey FOREIGN KEY (recorded_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: merit_items merit_items_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.merit_items
    ADD CONSTRAINT merit_items_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: mfa_challenges mfa_challenges_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mfa_challenges
    ADD CONSTRAINT mfa_challenges_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: notifications notifications_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notifications
    ADD CONSTRAINT notifications_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: notifications notifications_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notifications
    ADD CONSTRAINT notifications_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: oauth2_accounts oauth2_accounts_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.oauth2_accounts
    ADD CONSTRAINT oauth2_accounts_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: overtime_applications overtime_applications_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: overtime_applications overtime_applications_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: overtime_applications overtime_applications_reviewed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_reviewed_by_fkey FOREIGN KEY (reviewed_by) REFERENCES public.users(id);

--
-- Name: overtime_applications overtime_applications_run_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_run_tenant_fkey FOREIGN KEY (payroll_run_id, company_id) REFERENCES public.payroll_runs(id, company_id);

--
-- Name: overtime_applications overtime_applications_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_applications_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: overtime_applications overtime_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.overtime_applications
    ADD CONSTRAINT overtime_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: passkey_challenges passkey_challenges_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.passkey_challenges
    ADD CONSTRAINT passkey_challenges_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: passkey_credentials passkey_credentials_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.passkey_credentials
    ADD CONSTRAINT passkey_credentials_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: password_reset_requests password_reset_requests_reviewed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.password_reset_requests
    ADD CONSTRAINT password_reset_requests_reviewed_by_fkey FOREIGN KEY (reviewed_by) REFERENCES public.users(id);

--
-- Name: password_reset_requests password_reset_requests_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.password_reset_requests
    ADD CONSTRAINT password_reset_requests_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: payroll_entries payroll_entries_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: payroll_entries payroll_entries_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: payroll_entries payroll_entries_leave_request_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_leave_request_tenant_fkey FOREIGN KEY (leave_request_id, company_id) REFERENCES public.leave_requests(id, company_id) ON DELETE SET NULL (leave_request_id);

--
-- Name: payroll_entries payroll_entries_overtime_application_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_overtime_application_tenant_fkey FOREIGN KEY (overtime_application_id, company_id) REFERENCES public.overtime_applications(id, company_id) ON DELETE SET NULL (overtime_application_id);

--
-- Name: payroll_entries payroll_entries_run_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_run_tenant_fkey FOREIGN KEY (payroll_run_id, company_id) REFERENCES public.payroll_runs(id, company_id);

--
-- Name: payroll_groups payroll_groups_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_groups
    ADD CONSTRAINT payroll_groups_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: payroll_item_details payroll_item_details_payroll_item_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_item_details
    ADD CONSTRAINT payroll_item_details_payroll_item_id_fkey FOREIGN KEY (payroll_item_id) REFERENCES public.payroll_items(id);

--
-- Name: payroll_items payroll_items_employee_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_items
    ADD CONSTRAINT payroll_items_employee_id_fkey FOREIGN KEY (employee_id) REFERENCES public.employees(id);

--
-- Name: payroll_items payroll_items_payroll_run_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_items
    ADD CONSTRAINT payroll_items_payroll_run_id_fkey FOREIGN KEY (payroll_run_id) REFERENCES public.payroll_runs(id);

--
-- Name: payroll_opening_balance_batches payroll_opening_balance_batches_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_opening_balance_batches
    ADD CONSTRAINT payroll_opening_balance_batches_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: payroll_opening_balance_batches payroll_opening_balance_batches_imported_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_opening_balance_batches
    ADD CONSTRAINT payroll_opening_balance_batches_imported_by_fkey FOREIGN KEY (imported_by) REFERENCES public.users(id) ON DELETE RESTRICT;

--
-- Name: payroll_opening_balance_batches payroll_opening_balance_batches_reconciled_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_opening_balance_batches
    ADD CONSTRAINT payroll_opening_balance_batches_reconciled_by_fkey FOREIGN KEY (reconciled_by) REFERENCES public.users(id) ON DELETE RESTRICT;

--
-- Name: payroll_runs payroll_runs_approved_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_approved_by_fkey FOREIGN KEY (approved_by) REFERENCES public.users(id);

--
-- Name: payroll_runs payroll_runs_cancelled_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_cancelled_by_fkey FOREIGN KEY (cancelled_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: payroll_runs payroll_runs_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: payroll_runs payroll_runs_group_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_group_tenant_fkey FOREIGN KEY (payroll_group_id, company_id) REFERENCES public.payroll_groups(id, company_id);

--
-- Name: payroll_runs payroll_runs_locked_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_locked_by_fkey FOREIGN KEY (locked_by) REFERENCES public.users(id);

--
-- Name: payroll_runs payroll_runs_processed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_processed_by_fkey FOREIGN KEY (processed_by) REFERENCES public.users(id);

--
-- Name: payroll_runs payroll_runs_submitted_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.payroll_runs
    ADD CONSTRAINT payroll_runs_submitted_by_fkey FOREIGN KEY (submitted_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: pcb_brackets pcb_brackets_rule_set_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pcb_brackets
    ADD CONSTRAINT pcb_brackets_rule_set_id_fkey FOREIGN KEY (rule_set_id) REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT;

--
-- Name: pcb_reliefs pcb_reliefs_rule_set_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pcb_reliefs
    ADD CONSTRAINT pcb_reliefs_rule_set_id_fkey FOREIGN KEY (rule_set_id) REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT;

--
-- Name: platform_settings platform_settings_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.platform_settings
    ADD CONSTRAINT platform_settings_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id);

--
-- Name: push_outbox push_outbox_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_outbox
    ADD CONSTRAINT push_outbox_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: push_outbox push_outbox_notification_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_outbox
    ADD CONSTRAINT push_outbox_notification_id_fkey FOREIGN KEY (notification_id) REFERENCES public.notifications(id) ON DELETE SET NULL;

--
-- Name: push_outbox push_outbox_subscription_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_outbox
    ADD CONSTRAINT push_outbox_subscription_id_fkey FOREIGN KEY (subscription_id) REFERENCES public.push_subscriptions(id) ON DELETE CASCADE;

--
-- Name: push_outbox push_outbox_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_outbox
    ADD CONSTRAINT push_outbox_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: push_subscriptions push_subscriptions_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_subscriptions
    ADD CONSTRAINT push_subscriptions_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE SET NULL;

--
-- Name: push_subscriptions push_subscriptions_session_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_subscriptions
    ADD CONSTRAINT push_subscriptions_session_id_fkey FOREIGN KEY (session_id) REFERENCES public.user_sessions(id) ON DELETE CASCADE;

--
-- Name: push_subscriptions push_subscriptions_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.push_subscriptions
    ADD CONSTRAINT push_subscriptions_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: refresh_tokens refresh_tokens_session_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.refresh_tokens
    ADD CONSTRAINT refresh_tokens_session_id_fkey FOREIGN KEY (session_id) REFERENCES public.user_sessions(id) ON DELETE CASCADE;

--
-- Name: refresh_tokens refresh_tokens_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.refresh_tokens
    ADD CONSTRAINT refresh_tokens_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: salary_history salary_history_approved_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.salary_history
    ADD CONSTRAINT salary_history_approved_by_fkey FOREIGN KEY (approved_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: salary_history salary_history_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.salary_history
    ADD CONSTRAINT salary_history_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: shift_templates shift_templates_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.shift_templates
    ADD CONSTRAINT shift_templates_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: socso_rates socso_rates_rule_set_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.socso_rates
    ADD CONSTRAINT socso_rates_rule_set_id_fkey FOREIGN KEY (rule_set_id) REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT;

--
-- Name: team_members team_members_employee_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.team_members
    ADD CONSTRAINT team_members_employee_id_fkey FOREIGN KEY (employee_id) REFERENCES public.employees(id) ON DELETE CASCADE;

--
-- Name: team_members team_members_team_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.team_members
    ADD CONSTRAINT team_members_team_id_fkey FOREIGN KEY (team_id) REFERENCES public.teams(id) ON DELETE CASCADE;

--
-- Name: teams teams_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.teams
    ADD CONSTRAINT teams_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: teams teams_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.teams
    ADD CONSTRAINT teams_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

--
-- Name: teams teams_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.teams
    ADD CONSTRAINT teams_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id);

--
-- Name: tp3_records tp3_records_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.tp3_records
    ADD CONSTRAINT tp3_records_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id);

--
-- Name: uploaded_files uploaded_files_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uploaded_files
    ADD CONSTRAINT uploaded_files_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: uploaded_files uploaded_files_uploaded_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.uploaded_files
    ADD CONSTRAINT uploaded_files_uploaded_by_fkey FOREIGN KEY (uploaded_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: user_companies user_companies_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_companies
    ADD CONSTRAINT user_companies_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: user_companies user_companies_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_companies
    ADD CONSTRAINT user_companies_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: user_group_members user_group_members_added_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_members
    ADD CONSTRAINT user_group_members_added_by_fkey FOREIGN KEY (added_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: user_group_members user_group_members_group_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_members
    ADD CONSTRAINT user_group_members_group_id_fkey FOREIGN KEY (group_id) REFERENCES public.user_groups(id) ON DELETE CASCADE;

--
-- Name: user_group_members user_group_members_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_members
    ADD CONSTRAINT user_group_members_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: user_group_permissions user_group_permissions_granted_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_permissions
    ADD CONSTRAINT user_group_permissions_granted_by_fkey FOREIGN KEY (granted_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: user_group_permissions user_group_permissions_group_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_group_permissions
    ADD CONSTRAINT user_group_permissions_group_id_fkey FOREIGN KEY (group_id) REFERENCES public.user_groups(id) ON DELETE CASCADE;

--
-- Name: user_groups user_groups_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_groups
    ADD CONSTRAINT user_groups_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE;

--
-- Name: user_groups user_groups_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_groups
    ADD CONSTRAINT user_groups_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: user_groups user_groups_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_groups
    ADD CONSTRAINT user_groups_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: user_sessions user_sessions_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_sessions
    ADD CONSTRAINT user_sessions_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: user_totp_backup_codes user_totp_backup_codes_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_totp_backup_codes
    ADD CONSTRAINT user_totp_backup_codes_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: user_totp user_totp_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_totp
    ADD CONSTRAINT user_totp_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

--
-- Name: users users_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
-- Name: users users_deleted_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_deleted_by_fkey FOREIGN KEY (deleted_by) REFERENCES public.users(id) ON DELETE SET NULL;

--
-- Name: users users_employee_tenant_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_employee_tenant_fkey FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE SET NULL (employee_id);

--
-- Name: working_day_config working_day_config_company_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.working_day_config
    ADD CONSTRAINT working_day_config_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id);

--
--

SET check_function_bodies = true;
