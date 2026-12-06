-- Phase 2: Dedicated Pay Components catalog with statutory flags, proration mode, EA box, and GL code.
-- Version 1054 sits above 1053. Do not reuse a retired version.

CREATE TABLE public.pay_components (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid NOT NULL,
    code character varying(50) NOT NULL,
    name character varying(120) NOT NULL,
    description character varying(500),
    category character varying(20) NOT NULL,
    item_type character varying(50) NOT NULL,
    subject_to_epf boolean DEFAULT true NOT NULL,
    subject_to_socso boolean DEFAULT true NOT NULL,
    subject_to_eis boolean DEFAULT true NOT NULL,
    subject_to_pcb boolean DEFAULT true NOT NULL,
    subject_to_hrdf boolean DEFAULT true NOT NULL,
    tax_exempt_cap_sen bigint,
    proration_mode character varying(20) DEFAULT 'calendar_days'::character varying NOT NULL,
    ea_form_box character varying(20),
    gl_account_code character varying(40),
    sort_order integer DEFAULT 0 NOT NULL,
    is_system boolean DEFAULT false NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_by uuid,
    updated_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT pay_components_pkey PRIMARY KEY (id),
    CONSTRAINT pay_components_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT pay_components_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL,
    CONSTRAINT pay_components_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL,
    CONSTRAINT pay_components_code_chk CHECK ((code)::text ~ '^[A-Z][A-Z0-9_]{1,49}$'::text),
    CONSTRAINT pay_components_name_not_blank CHECK (btrim((name)::text) <> ''::text),
    CONSTRAINT pay_components_category_chk CHECK ((category)::text IN ('earning', 'deduction')),
    CONSTRAINT pay_components_item_type_not_blank CHECK (btrim((item_type)::text) <> ''::text),
    CONSTRAINT pay_components_tax_exempt_cap_chk CHECK (tax_exempt_cap_sen IS NULL OR (tax_exempt_cap_sen >= 0 AND tax_exempt_cap_sen <= 100000000000::bigint)),
    CONSTRAINT pay_components_proration_mode_chk CHECK ((proration_mode)::text IN ('calendar_days', 'none')),
    CONSTRAINT pay_components_deduction_flags_chk CHECK (
        (category)::text <> 'deduction'::text
        OR (
            subject_to_epf = false
            AND subject_to_socso = false
            AND subject_to_eis = false
            AND subject_to_pcb = false
            AND subject_to_hrdf = false
            AND tax_exempt_cap_sen IS NULL
        )
    ),
    CONSTRAINT pay_components_id_company_key UNIQUE (id, company_id)
);

CREATE UNIQUE INDEX pay_components_company_code_key
    ON public.pay_components (company_id, lower(btrim((code)::text)));

CREATE INDEX idx_pay_components_company_active
    ON public.pay_components (company_id, category, sort_order, name)
    WHERE is_active = true;

CREATE TRIGGER pay_components_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.pay_components
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

-- Link pay_component_id to employee_allowances, payroll_entries, and payroll_item_details
ALTER TABLE public.employee_allowances
    ADD COLUMN pay_component_id uuid;

ALTER TABLE ONLY public.employee_allowances
    ADD CONSTRAINT employee_allowances_pay_component_tenant_fkey
    FOREIGN KEY (pay_component_id, company_id)
    REFERENCES public.pay_components(id, company_id) ON DELETE RESTRICT;

CREATE INDEX idx_employee_allowances_pay_component
    ON public.employee_allowances (pay_component_id)
    WHERE pay_component_id IS NOT NULL;

ALTER TABLE public.payroll_entries
    ADD COLUMN pay_component_id uuid;

ALTER TABLE ONLY public.payroll_entries
    ADD CONSTRAINT payroll_entries_pay_component_tenant_fkey
    FOREIGN KEY (pay_component_id, company_id)
    REFERENCES public.pay_components(id, company_id) ON DELETE RESTRICT;

CREATE INDEX idx_payroll_entries_pay_component
    ON public.payroll_entries (pay_component_id)
    WHERE pay_component_id IS NOT NULL;

ALTER TABLE public.payroll_item_details
    ADD COLUMN pay_component_id uuid;

ALTER TABLE ONLY public.payroll_item_details
    ADD CONSTRAINT payroll_item_details_pay_component_id_fkey
    FOREIGN KEY (pay_component_id)
    REFERENCES public.pay_components(id) ON DELETE SET NULL;

CREATE INDEX idx_payroll_item_details_pay_component
    ON public.payroll_item_details (pay_component_id)
    WHERE pay_component_id IS NOT NULL;

CREATE FUNCTION public.enforce_payroll_item_detail_component_company() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
    AS $$
BEGIN
    IF NEW.pay_component_id IS NOT NULL AND NOT EXISTS (
        SELECT 1
        FROM public.payroll_items pi
        JOIN public.payroll_runs pr ON pr.id = pi.payroll_run_id
        JOIN public.pay_components pc ON pc.id = NEW.pay_component_id
        WHERE pi.id = NEW.payroll_item_id
          AND pc.company_id = pr.company_id
    ) THEN
        RAISE EXCEPTION 'Payroll item detail pay component must belong to the same company'
            USING ERRCODE = '23514', CONSTRAINT = 'payroll_item_details_pay_component_same_company_check';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER payroll_item_details_pay_component_company_trigger
    BEFORE INSERT OR UPDATE OF payroll_item_id, pay_component_id ON public.payroll_item_details
    FOR EACH ROW EXECUTE FUNCTION public.enforce_payroll_item_detail_component_company();

-- Seed 11 default Malaysian pay components for all existing companies
INSERT INTO public.pay_components (
    company_id, code, name, description, category, item_type,
    subject_to_epf, subject_to_socso, subject_to_eis, subject_to_pcb, subject_to_hrdf,
    tax_exempt_cap_sen, proration_mode, ea_form_box, gl_account_code, sort_order, is_system
)
SELECT c.id, defaults.code, defaults.name, defaults.description, defaults.category, defaults.item_type,
       defaults.subject_to_epf, defaults.subject_to_socso, defaults.subject_to_eis,
       defaults.subject_to_pcb, defaults.subject_to_hrdf, defaults.tax_exempt_cap_sen,
       defaults.proration_mode, defaults.ea_form_box, defaults.gl_account_code, defaults.sort_order, true
FROM public.companies c
CROSS JOIN (VALUES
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

-- Keep provision_company_defaults seeding both default code_items and default pay_components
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
