-- Wave 4: HR Operations (default document categories, max_overtime_hours_per_day seed),
-- recurring holiday exceptions, per-user notification preferences, email CC/BCC/attachment columns,
-- and platform audit partial index.
-- Version 1057 sits above 1056. Do not reuse a retired version.

-- 1. Create holiday_exceptions for single-year recurring holiday overrides or suppressions
CREATE TABLE IF NOT EXISTS public.holiday_exceptions (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    holiday_id uuid NOT NULL REFERENCES public.holidays(id) ON DELETE CASCADE,
    occurrence_year integer NOT NULL,
    override_date date,
    override_name character varying(150),
    override_holiday_type character varying(30),
    override_description text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    CONSTRAINT holiday_exceptions_holiday_year_key UNIQUE (holiday_id, occurrence_year),
    CONSTRAINT holiday_exceptions_type_check CHECK (
        override_holiday_type IS NULL
        OR (override_holiday_type)::text IN ('public_holiday', 'company_holiday', 'replacement_leave', 'state_holiday')
    )
);

CREATE INDEX IF NOT EXISTS idx_holiday_exceptions_company_year
    ON public.holiday_exceptions (company_id, occurrence_year);

CREATE TRIGGER holiday_exceptions_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.holiday_exceptions
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

-- 2. Create user_notification_preferences for per-user channel preferences by category
CREATE TABLE IF NOT EXISTS public.user_notification_preferences (
    id uuid DEFAULT uuidv7() NOT NULL PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES public.users(id) ON DELETE CASCADE,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    category character varying(40) NOT NULL,
    in_app_enabled boolean DEFAULT true NOT NULL,
    push_enabled boolean DEFAULT true NOT NULL,
    email_enabled boolean DEFAULT true NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT user_notification_preferences_unique UNIQUE (user_id, company_id, category),
    CONSTRAINT user_notification_preferences_category_check CHECK (
        (category)::text IN ('payroll', 'approvals', 'shifts', 'attendance', 'compliance', 'system')
    )
);

CREATE INDEX IF NOT EXISTS idx_user_notif_prefs_user_company
    ON public.user_notification_preferences (user_id, company_id);

CREATE TRIGGER user_notification_preferences_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.user_notification_preferences
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

-- 3. Extend email_logs with CC, BCC, Reply-To, and optional attachment filename
ALTER TABLE public.email_logs
    ADD COLUMN IF NOT EXISTS cc_emails text,
    ADD COLUMN IF NOT EXISTS bcc_emails text,
    ADD COLUMN IF NOT EXISTS reply_to character varying(500),
    ADD COLUMN IF NOT EXISTS attachment_filename character varying(255);

-- 4. Partial index for platform-level audit log queries (company_id IS NULL)
CREATE INDEX IF NOT EXISTS idx_audit_logs_platform_created
    ON public.audit_logs (created_at DESC)
    WHERE company_id IS NULL;

-- 5. Backfill default document categories and max_overtime_hours_per_day for existing companies
INSERT INTO public.document_categories (company_id, name, description, is_active)
SELECT c.id, defaults.name, defaults.description, true
FROM public.companies c
CROSS JOIN (VALUES
    ('Employment Contracts', 'Offer letters, employment agreements, and confirmations'),
    ('Identification & Permits', 'NRIC, passport copies, work permits, and visas'),
    ('Statutory & Tax', 'EPF, SOCSO, LHDN CP22/CP22A, TP1, and TP3 forms'),
    ('Medical & Leave Certificates', 'Medical certificates, hospitalisation notes, and supporting documents'),
    ('HR Letters & Policies', 'Warning, promotion, appraisal, and policy acknowledgement letters'),
    ('Certificates & Training', 'Academic qualifications, licences, and HRD Corp training certificates')
) AS defaults(name, description)
ON CONFLICT (company_id, name) DO NOTHING;

INSERT INTO public.company_settings (
    company_id, category, key, value, label, description
)
SELECT c.id, 'payroll', 'max_overtime_hours_per_day', '"4"'::jsonb,
       'Max OT Hours Per Day', 'Maximum billable overtime hours per shift day (EA 1955 s.60A(4))'
FROM public.companies c
ON CONFLICT (company_id, category, key) DO NOTHING;

-- 6. Update provision_company_defaults to seed document_categories and max_overtime_hours_per_day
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
