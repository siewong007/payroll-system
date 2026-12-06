-- Wave 5: Strategic Platform & Enterprise Roadmap
-- 5A: Off-cycle / bonus / commission / final-settlement payroll runs
-- 5B: Org reporting hierarchy, multi-level approval rules, OOO delegations,
--     four-eyes salary approval, and ESS profile/bank/tax-relief change requests
-- 5C: Shift swaps, attendance break punches, and carpool anomaly pair dismissals
-- 5D: Structured multilingual notifications
-- 5E: Lease-based background_jobs recovery

-- ============================================================================
-- 5A. Off-cycle & Multi-Run Payroll Support
-- ============================================================================

ALTER TABLE public.payroll_runs
    ADD COLUMN IF NOT EXISTS run_type text NOT NULL DEFAULT 'regular',
    ADD COLUMN IF NOT EXISTS run_sequence integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS employee_ids uuid[];

ALTER TABLE public.payroll_runs
    ADD CONSTRAINT payroll_runs_run_type_check
        CHECK (run_type IN ('regular', 'bonus', 'commission', 'off_cycle', 'final_settlement')),
    ADD CONSTRAINT payroll_runs_run_sequence_check
        CHECK (run_sequence >= 1 AND run_sequence <= 99);

DROP INDEX IF EXISTS public.payroll_runs_one_active_period;

CREATE UNIQUE INDEX payroll_runs_one_active_regular_period
    ON public.payroll_runs USING btree (company_id, payroll_group_id, period_year, period_month)
    WHERE (status <> 'cancelled'::public.payroll_status AND run_type = 'regular');

CREATE UNIQUE INDEX payroll_runs_active_seq_unique
    ON public.payroll_runs USING btree (
        company_id, payroll_group_id, period_year, period_month, run_type, run_sequence
    )
    WHERE (status <> 'cancelled'::public.payroll_status);

DROP INDEX IF EXISTS public.background_jobs_one_active_payroll_run;

CREATE UNIQUE INDEX background_jobs_one_active_payroll_run
    ON public.background_jobs USING btree (
        company_id,
        (payload ->> 'payroll_group_id'),
        (payload ->> 'period_year'),
        (payload ->> 'period_month'),
        COALESCE(payload ->> 'run_type', 'regular')
    )
    WHERE ((job_type)::text = 'payroll_run'::text AND status IN ('pending', 'running'));

DROP INDEX IF EXISTS public.background_jobs_one_active_employee_import;

CREATE UNIQUE INDEX background_jobs_one_active_employee_import
    ON public.background_jobs USING btree (
        company_id,
        (payload ->> 'session_id')
    )
    WHERE (
        (job_type)::text = 'employee_import'::text
        AND status IN ('pending', 'running')
        AND (payload ->> 'session_id') IS NOT NULL
    );

-- ============================================================================
-- 5B. Hierarchy, Approval Routing, Delegations, Four-Eyes Salary & ESS Changes
-- ============================================================================

ALTER TABLE public.employees
    ADD COLUMN IF NOT EXISTS manager_id uuid;

ALTER TABLE public.employees
    ADD CONSTRAINT employees_manager_not_self_check
        CHECK (manager_id IS NULL OR manager_id <> id),
    ADD CONSTRAINT employees_manager_tenant_fkey
        FOREIGN KEY (manager_id, company_id)
        REFERENCES public.employees(id, company_id)
        ON DELETE SET NULL (manager_id);

CREATE INDEX idx_employees_company_manager
    ON public.employees USING btree (company_id, manager_id)
    WHERE manager_id IS NOT NULL;

CREATE TABLE public.approval_rules (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    entity_type text NOT NULL,
    min_amount_sen bigint NOT NULL DEFAULT 0,
    min_days numeric(5,2) NOT NULL DEFAULT 0,
    required_levels integer NOT NULL DEFAULT 1,
    escalate_role text,
    is_active boolean NOT NULL DEFAULT true,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    CONSTRAINT approval_rules_entity_type_check
        CHECK (entity_type IN ('leave', 'claim', 'overtime')),
    CONSTRAINT approval_rules_thresholds_check
        CHECK (min_amount_sen >= 0 AND min_days >= 0),
    CONSTRAINT approval_rules_levels_check
        CHECK (required_levels IN (1, 2)),
    CONSTRAINT approval_rules_escalate_role_check
        CHECK (escalate_role IS NULL OR escalate_role IN ('hr_manager', 'finance', 'admin', 'super_admin')),
    CONSTRAINT approval_rules_escalate_consistency_check
        CHECK (required_levels = 1 OR escalate_role IS NOT NULL)
);

CREATE INDEX idx_approval_rules_company_entity
    ON public.approval_rules USING btree (company_id, entity_type, is_active);

CREATE TRIGGER trg_approval_rules_immutable_company
    BEFORE UPDATE ON public.approval_rules
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TABLE public.approval_delegations (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    delegator_user_id uuid NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
    delegate_user_id uuid NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
    scope text NOT NULL DEFAULT 'all',
    starts_at date NOT NULL,
    ends_at date NOT NULL,
    reason text,
    is_active boolean NOT NULL DEFAULT true,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    CONSTRAINT approval_delegations_scope_check
        CHECK (scope IN ('all', 'leave', 'claim', 'overtime')),
    CONSTRAINT approval_delegations_dates_check
        CHECK (ends_at >= starts_at),
    CONSTRAINT approval_delegations_not_self_check
        CHECK (delegator_user_id <> delegate_user_id)
);

CREATE INDEX idx_approval_delegations_delegate
    ON public.approval_delegations USING btree (company_id, delegate_user_id, is_active, starts_at, ends_at);

CREATE INDEX idx_approval_delegations_delegator
    ON public.approval_delegations USING btree (company_id, delegator_user_id, is_active);

CREATE TRIGGER trg_approval_delegations_immutable_company
    BEFORE UPDATE ON public.approval_delegations
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

ALTER TABLE public.leave_requests
    ADD COLUMN IF NOT EXISTS current_approval_level integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS required_approval_levels integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS level1_reviewed_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS level1_reviewed_at timestamp with time zone,
    ADD COLUMN IF NOT EXISTS level1_review_notes text;

ALTER TABLE public.leave_requests
    ADD CONSTRAINT leave_requests_approval_levels_check
        CHECK (
            required_approval_levels IN (1, 2)
            AND current_approval_level >= 1
            AND current_approval_level <= required_approval_levels
        ),
    ADD CONSTRAINT leave_requests_level1_pair_check
        CHECK (level1_reviewed_by IS NULL OR level1_reviewed_at IS NOT NULL);

ALTER TABLE public.claims
    ADD COLUMN IF NOT EXISTS current_approval_level integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS required_approval_levels integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS level1_reviewed_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS level1_reviewed_at timestamp with time zone,
    ADD COLUMN IF NOT EXISTS level1_review_notes text;

ALTER TABLE public.claims
    ADD CONSTRAINT claims_approval_levels_check
        CHECK (
            required_approval_levels IN (1, 2)
            AND current_approval_level >= 1
            AND current_approval_level <= required_approval_levels
        ),
    ADD CONSTRAINT claims_level1_pair_check
        CHECK (level1_reviewed_by IS NULL OR level1_reviewed_at IS NOT NULL);

ALTER TABLE public.overtime_applications
    ADD COLUMN IF NOT EXISTS current_approval_level integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS required_approval_levels integer NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS level1_reviewed_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS level1_reviewed_at timestamp with time zone,
    ADD COLUMN IF NOT EXISTS level1_review_notes text;

ALTER TABLE public.overtime_applications
    ADD CONSTRAINT overtime_applications_approval_levels_check
        CHECK (
            required_approval_levels IN (1, 2)
            AND current_approval_level >= 1
            AND current_approval_level <= required_approval_levels
        ),
    ADD CONSTRAINT overtime_applications_level1_pair_check
        CHECK (level1_reviewed_by IS NULL OR level1_reviewed_at IS NOT NULL);

ALTER TABLE public.salary_history
    ADD COLUMN IF NOT EXISTS approval_status text NOT NULL DEFAULT 'approved',
    ADD COLUMN IF NOT EXISTS rejected_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS rejected_at timestamp with time zone,
    ADD COLUMN IF NOT EXISTS review_notes text;

ALTER TABLE public.salary_history
    ADD CONSTRAINT salary_history_approval_status_check
        CHECK (approval_status IN ('pending', 'approved', 'rejected')),
    ADD CONSTRAINT salary_history_rejection_pair_check
        CHECK (rejected_by IS NULL OR rejected_at IS NOT NULL);

CREATE INDEX idx_salary_history_company_approval
    ON public.salary_history USING btree (company_id, approval_status, created_at DESC);

CREATE TABLE public.employee_change_requests (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    employee_id uuid NOT NULL,
    requested_by uuid NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
    request_type text NOT NULL,
    payload jsonb NOT NULL,
    reason text,
    status text NOT NULL DEFAULT 'pending',
    reviewed_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    reviewed_at timestamp with time zone,
    review_notes text,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    CONSTRAINT employee_change_requests_type_check
        CHECK (request_type IN ('bank_account', 'contact_details', 'tax_relief')),
    CONSTRAINT employee_change_requests_status_check
        CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')),
    CONSTRAINT employee_change_requests_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE
);

CREATE INDEX idx_employee_change_requests_company_status
    ON public.employee_change_requests USING btree (company_id, status, created_at DESC);

CREATE INDEX idx_employee_change_requests_company_emp
    ON public.employee_change_requests USING btree (company_id, employee_id, created_at DESC);

CREATE TRIGGER trg_employee_change_requests_immutable_company
    BEFORE UPDATE ON public.employee_change_requests
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

INSERT INTO public.company_settings (
    company_id, category, key, value, label, description
)
SELECT
    c.id,
    'payroll',
    'require_salary_change_approval',
    '"false"'::jsonb,
    'Require Four-Eyes Salary Approval',
    'Require a second approver before employee salary changes take effect'
FROM public.companies c
ON CONFLICT (company_id, category, key) DO NOTHING;

CREATE OR REPLACE FUNCTION public.provision_company_defaults(p_company_id uuid, p_actor_id uuid DEFAULT NULL::uuid) RETURNS void
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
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
            company_id, name, description, default_days, is_paid, is_system,
            count_mode, prorate_mid_year, requires_attachment, tenure_tiers
        ) VALUES
            (
                p_company_id,
                'Annual Leave',
                'Paid annual leave entitlement (EA 1955 s.60E)',
                14,
                true,
                true,
                'working_days',
                true,
                false,
                '[{"min_years":0,"max_years":2,"days":8},{"min_years":2,"max_years":5,"days":12},{"min_years":5,"max_years":null,"days":16}]'::jsonb
            ),
            (
                p_company_id,
                'Sick Leave',
                'Paid outpatient sick leave (EA 1955 s.60F)',
                14,
                true,
                true,
                'working_days',
                false,
                false,
                '[{"min_years":0,"max_years":2,"days":14},{"min_years":2,"max_years":5,"days":18},{"min_years":5,"max_years":null,"days":22}]'::jsonb
            ),
            (
                p_company_id,
                'Hospitalisation Leave',
                'Paid hospitalisation leave (EA 1955 s.60F)',
                60,
                true,
                true,
                'working_days',
                false,
                true,
                NULL
            ),
            (
                p_company_id,
                'Compassionate Leave',
                'Bereavement / compassionate leave',
                3,
                true,
                true,
                'working_days',
                false,
                false,
                NULL
            ),
            (
                p_company_id,
                'Maternity Leave',
                'Paid maternity leave (EA 1955 s.37 — 98 consecutive days)',
                98,
                true,
                true,
                'calendar_days',
                false,
                false,
                NULL
            ),
            (
                p_company_id,
                'Paternity Leave',
                'Paid paternity leave (EA 1955 s.60FA — 7 consecutive days)',
                7,
                true,
                true,
                'calendar_days',
                false,
                false,
                NULL
            ),
            (
                p_company_id,
                'Marriage Leave',
                'Leave for own marriage',
                3,
                true,
                true,
                'working_days',
                false,
                false,
                NULL
            ),
            (
                p_company_id,
                'Unpaid Leave',
                'Unpaid leave',
                365,
                false,
                true,
                'working_days',
                false,
                false,
                NULL
            )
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
        ('payroll', 'max_overtime_hours_per_day', '"4"', 'Max OT Hours Per Day', 'Maximum billable overtime hours per shift day (EA 1955 s.60A(4))'),
        ('payroll', 'require_salary_change_approval', '"false"', 'Require Four-Eyes Salary Approval', 'Require a second approver before employee salary changes take effect'),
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

    INSERT INTO document_categories (company_id, name, description, is_active)
    VALUES
        (p_company_id, 'Employment Contracts', 'Offer letters, employment agreements, and confirmations', true),
        (p_company_id, 'Identification & Permits', 'NRIC, passport copies, work permits, and visas', true),
        (p_company_id, 'Statutory & Tax', 'EPF, SOCSO, LHDN CP22/CP22A, TP1, and TP3 forms', true),
        (p_company_id, 'Medical & Leave Certificates', 'Medical certificates, hospitalisation notes, and supporting documents', true),
        (p_company_id, 'HR Letters & Policies', 'Warning, promotion, appraisal, and policy acknowledgement letters', true),
        (p_company_id, 'Certificates & Training', 'Academic qualifications, licences, and HRD Corp training certificates', true)
    ON CONFLICT (company_id, name) DO NOTHING;

    INSERT INTO code_items (company_id, group_code, code, label, labels_i18n, sort_order, is_system)
    SELECT p_company_id, 'CLAIM_CATEGORY', defaults.code, defaults.label, defaults.labels_i18n::jsonb, defaults.sort_order, true
    FROM (VALUES
        ('TRANSPORT', 'Transport', '{"ms":"Pengangkutan","zh-CN":"交通费","zh-TW":"交通費"}', 10),
        ('MEALS', 'Meals', '{"ms":"Makanan","zh-CN":"膳食费","zh-TW":"膳食費"}', 20),
        ('ACCOMMODATION', 'Accommodation', '{"ms":"Penginapan","zh-CN":"住宿费","zh-TW":"住宿費"}', 30),
        ('OFFICE_EXPENSES', 'Office Expenses', '{"ms":"Perbelanjaan Pejabat","zh-CN":"办公费用","zh-TW":"辦公費用"}', 40),
        ('MEDICAL', 'Medical', '{"ms":"Perubatan","zh-CN":"医疗费","zh-TW":"醫療費"}', 50),
        ('TRAINING', 'Training', '{"ms":"Latihan","zh-CN":"培训费","zh-TW":"培訓費"}', 60),
        ('ENTERTAINMENT', 'Entertainment', '{"ms":"Keraian","zh-CN":"招待费","zh-TW":"交際費"}', 70),
        ('OTHER', 'Other', '{"ms":"Lain-lain","zh-CN":"其他","zh-TW":"其他"}', 80)
    ) AS defaults(code, label, labels_i18n, sort_order)
    ON CONFLICT DO NOTHING;

    INSERT INTO code_items (company_id, group_code, code, label, labels_i18n, sort_order, is_system)
    VALUES (
        p_company_id, 'SALARY_GROUP', 'standard', 'Standard',
        '{"ms":"Standard","zh-CN":"标准","zh-TW":"標準"}'::jsonb, 10, true
    )
    ON CONFLICT DO NOTHING;

    INSERT INTO pay_components (
        company_id, code, name, description, category, item_type,
        subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
        tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code, sort_order, is_system,
        created_by, updated_by
    )
    SELECT p_company_id, defaults.code, defaults.name, defaults.description, defaults.category, defaults.item_type,
           defaults.subject_to_epf, defaults.subject_to_socso, defaults.subject_to_eis,
           defaults.subject_to_pcb, defaults.subject_to_hrdf, defaults.tax_exempt_cap_sen,
           defaults.proration_mode, defaults.ea_form_box, defaults.gl_account_code, defaults.sort_order, true,
           p_actor_id, p_actor_id
    FROM (VALUES
        ('FIXED_ALLOWANCE', 'Fixed Allowance', 'Regular monthly fixed allowance (prorated on incomplete month)', 'earning', 'allowance', true, true, true, true, true, NULL::bigint, 'calendar_days', 'B1b', '5005', 10),
        ('TRAVEL_ALLOWANCE', 'Travelling Allowance', 'Official travel / petrol allowance (EPF/SOCSO/EIS exempt; RM6,000/yr tax exemption reference)', 'earning', 'allowance', false, false, false, true, false, 600000::bigint, 'none', 'G', '5006', 20),
        ('MEAL_ALLOWANCE', 'Meal Allowance', 'Fixed monthly meal allowance', 'earning', 'allowance', true, true, true, true, true, NULL::bigint, 'none', 'B1b', '5005', 30),
        ('PHONE_ALLOWANCE', 'Phone / Mobile Allowance', 'Monthly telecommunications allowance', 'earning', 'allowance', true, true, true, false, true, NULL::bigint, 'none', 'G', '5006', 40),
        ('BONUS', 'Bonus', 'Contractual or discretionary bonus (EPF/PCB applicable; SOCSO/EIS exempt)', 'earning', 'bonus', true, false, false, true, false, NULL::bigint, 'none', 'B1c', '5002', 50),
        ('COMMISSION', 'Sales Commission', 'Sales or performance commission', 'earning', 'commission', true, true, true, true, true, NULL::bigint, 'none', 'B1a', '5003', 60),
        ('SERVICE_CHARGE', 'Service Charge / Tip', 'Hotel / F&B service charge distribution (EPF/SOCSO/EIS exempt)', 'earning', 'other_earning', false, false, false, true, false, NULL::bigint, 'none', 'B1b', '5005', 70),
        ('GRATUITY', 'Gratuity / Payment in Lieu', 'Gratuity or termination payment (EPF/SOCSO/EIS exempt)', 'earning', 'other_earning', false, false, false, true, false, NULL::bigint, 'none', 'B1d', '5009', 80),
        ('STAFF_LOAN', 'Staff Loan Repayment', 'Monthly staff loan instalment deduction', 'deduction', 'loan', false, false, false, false, false, NULL::bigint, 'none', NULL, '2160', 90),
        ('SALARY_ADVANCE', 'Salary Advance Recovery', 'Recovery of prior salary advance', 'deduction', 'manual_deduction', false, false, false, false, false, NULL::bigint, 'none', NULL, '1210', 100),
        ('OTHER_DEDUCTION', 'Other Deduction', 'Miscellaneous post-tax deduction', 'deduction', 'other_deduction', false, false, false, false, false, NULL::bigint, 'none', NULL, '2190', 110)
    ) AS defaults(
        code, name, description, category, item_type,
        subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
        tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code, sort_order
    )
    ON CONFLICT DO NOTHING;
END
$$;

-- ============================================================================
-- 5C. Shift Swaps, Break Punches & Carpool Anomaly Pair Dismissals
-- ============================================================================

CREATE TABLE public.shift_swaps (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    requester_employee_id uuid NOT NULL,
    target_employee_id uuid NOT NULL,
    requester_work_date date NOT NULL,
    target_work_date date NOT NULL,
    reason text,
    status text NOT NULL DEFAULT 'pending_peer',
    peer_responded_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    peer_responded_at timestamp with time zone,
    reviewed_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    reviewed_at timestamp with time zone,
    review_notes text,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    CONSTRAINT shift_swaps_status_check
        CHECK (status IN ('pending_peer', 'pending_manager', 'approved', 'rejected', 'cancelled')),
    CONSTRAINT shift_swaps_distinct_employees_check
        CHECK (requester_employee_id <> target_employee_id),
    CONSTRAINT shift_swaps_requester_tenant_fkey
        FOREIGN KEY (requester_employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE,
    CONSTRAINT shift_swaps_target_tenant_fkey
        FOREIGN KEY (target_employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE
);

CREATE INDEX idx_shift_swaps_company_status
    ON public.shift_swaps USING btree (company_id, status, created_at DESC);

CREATE INDEX idx_shift_swaps_company_employees
    ON public.shift_swaps USING btree (company_id, requester_employee_id, target_employee_id);

CREATE TRIGGER trg_shift_swaps_immutable_company
    BEFORE UPDATE ON public.shift_swaps
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

ALTER TABLE public.attendance_records
    ADD CONSTRAINT attendance_records_id_company_key UNIQUE (id, company_id);

CREATE TABLE public.attendance_breaks (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    attendance_record_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    started_at timestamp with time zone NOT NULL DEFAULT now(),
    ended_at timestamp with time zone,
    break_type text NOT NULL DEFAULT 'lunch',
    notes text,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    CONSTRAINT attendance_breaks_type_check
        CHECK (break_type IN ('lunch', 'prayer', 'rest', 'other')),
    CONSTRAINT attendance_breaks_order_check
        CHECK (ended_at IS NULL OR ended_at >= started_at),
    CONSTRAINT attendance_breaks_record_tenant_fkey
        FOREIGN KEY (attendance_record_id, company_id) REFERENCES public.attendance_records(id, company_id) ON DELETE CASCADE,
    CONSTRAINT attendance_breaks_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX attendance_breaks_one_open_per_record
    ON public.attendance_breaks USING btree (attendance_record_id)
    WHERE (ended_at IS NULL);

CREATE INDEX idx_attendance_breaks_company_emp_started
    ON public.attendance_breaks USING btree (company_id, employee_id, started_at DESC);

CREATE TRIGGER trg_attendance_breaks_immutable_company
    BEFORE UPDATE ON public.attendance_breaks
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TABLE public.attendance_anomaly_dismissals (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    employee_a_id uuid NOT NULL,
    employee_b_id uuid NOT NULL,
    reason text NOT NULL,
    dismissed_by uuid NOT NULL REFERENCES public.users(id) ON DELETE RESTRICT,
    dismissed_at timestamp with time zone NOT NULL DEFAULT now(),
    expires_at timestamp with time zone NOT NULL DEFAULT (now() + interval '180 days'),
    CONSTRAINT attendance_anomaly_dismissals_canonical_pair_check
        CHECK (employee_a_id < employee_b_id),
    CONSTRAINT attendance_anomaly_dismissals_reason_check
        CHECK (char_length(btrim(reason)) >= 3),
    CONSTRAINT attendance_anomaly_dismissals_emp_a_fkey
        FOREIGN KEY (employee_a_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE,
    CONSTRAINT attendance_anomaly_dismissals_emp_b_fkey
        FOREIGN KEY (employee_b_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX attendance_anomaly_dismissals_pair_unique
    ON public.attendance_anomaly_dismissals USING btree (company_id, employee_a_id, employee_b_id);

CREATE TRIGGER trg_attendance_anomaly_dismissals_immutable_company
    BEFORE UPDATE ON public.attendance_anomaly_dismissals
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

-- ============================================================================
-- 5D. Structured Multilingual Notifications
-- ============================================================================

ALTER TABLE public.notifications
    ADD COLUMN IF NOT EXISTS template_key text,
    ADD COLUMN IF NOT EXISTS params_json jsonb;

-- ============================================================================
-- 5E. Lease-Based Background Jobs Recovery
-- ============================================================================

ALTER TABLE public.background_jobs
    ADD COLUMN IF NOT EXISTS worker_id text,
    ADD COLUMN IF NOT EXISTS lease_expires_at timestamp with time zone;

CREATE INDEX idx_background_jobs_running_lease
    ON public.background_jobs USING btree (lease_expires_at)
    WHERE (status = 'running');
