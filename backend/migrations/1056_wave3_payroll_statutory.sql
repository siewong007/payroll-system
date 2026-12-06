-- Wave 3: Production Malaysian payroll, SOCSO/EIS coverage, LHDN MTD conformance,
-- pay component wage tracking, payslip security/logo/email dispatch, and bank settings.
-- Version 1056 sits above 1055. Do not reuse a retired version.

ALTER TABLE public.employees
    ADD COLUMN socso_prior_contributor boolean NOT NULL DEFAULT false,
    ADD COLUMN eis_prior_contributor boolean NOT NULL DEFAULT false,
    ADD COLUMN is_tax_resident boolean NOT NULL DEFAULT true,
    ADD COLUMN is_disabled boolean NOT NULL DEFAULT false,
    ADD COLUMN spouse_disabled boolean NOT NULL DEFAULT false,
    ADD COLUMN num_disabled_children integer NOT NULL DEFAULT 0
        CONSTRAINT employees_num_disabled_children_chk CHECK (num_disabled_children >= 0 AND num_disabled_children <= 30),
    ADD COLUMN num_children_18_plus_edu integer NOT NULL DEFAULT 0
        CONSTRAINT employees_num_children_18_plus_edu_chk CHECK (num_children_18_plus_edu >= 0 AND num_children_18_plus_edu <= 30),
    ADD COLUMN bik_monthly_sen bigint NOT NULL DEFAULT 0
        CONSTRAINT employees_bik_monthly_sen_chk CHECK (bik_monthly_sen >= 0 AND bik_monthly_sen <= 100000000000::bigint),
    ADD COLUMN vola_monthly_sen bigint NOT NULL DEFAULT 0
        CONSTRAINT employees_vola_monthly_sen_chk CHECK (vola_monthly_sen >= 0 AND vola_monthly_sen <= 100000000000::bigint);

ALTER TABLE public.payroll_items
    ADD COLUMN epf_wage bigint
        CONSTRAINT payroll_items_epf_wage_chk CHECK (epf_wage IS NULL OR epf_wage >= 0),
    ADD COLUMN socso_wage bigint
        CONSTRAINT payroll_items_socso_wage_chk CHECK (socso_wage IS NULL OR socso_wage >= 0),
    ADD COLUMN eis_wage bigint
        CONSTRAINT payroll_items_eis_wage_chk CHECK (eis_wage IS NULL OR eis_wage >= 0),
    ADD COLUMN hrdf_wage bigint
        CONSTRAINT payroll_items_hrdf_wage_chk CHECK (hrdf_wage IS NULL OR hrdf_wage >= 0),
    ADD COLUMN hrdf_levy bigint NOT NULL DEFAULT 0
        CONSTRAINT payroll_items_hrdf_levy_chk CHECK (hrdf_levy >= 0);

ALTER TABLE public.companies
    ADD COLUMN bank_originator_code character varying(50),
    ADD COLUMN payslip_mask_sensitive boolean NOT NULL DEFAULT false,
    ADD COLUMN payslip_pdf_password_mode character varying(20) NOT NULL DEFAULT 'none'
        CONSTRAINT companies_payslip_pdf_password_mode_chk CHECK (payslip_pdf_password_mode IN ('none', 'ic_last6'));

ALTER TABLE public.email_logs
    ADD COLUMN payslip_item_id uuid REFERENCES public.payroll_items(id) ON DELETE SET NULL;

CREATE INDEX idx_email_logs_payslip_item_id
    ON public.email_logs (payslip_item_id)
    WHERE payslip_item_id IS NOT NULL;

-- Ensure LHDN computerised-MTD combined SOCSO/EIS relief, spouse rebate, and disability/18+ child
-- reliefs exist across all configured PCB relief rule sets and years.
WITH existing_sets AS (
    SELECT DISTINCT rule_set_id, effective_year
    FROM public.pcb_reliefs
),
new_reliefs (relief_type, amount, description) AS (VALUES
    ('socso_eis_combined_relief', 35000::bigint, 'Combined SOCSO & EIS relief cap RM350 (ITA 1967 s.46(1)(n))'),
    ('tax_rebate_spouse', 40000::bigint, 'Spouse tax rebate RM400 if chargeable income <= RM35,000 (ITA 1967 s.6A(2))'),
    ('disabled_individual', 700000::bigint, 'Additional disabled individual relief RM7,000'),
    ('disabled_spouse', 600000::bigint, 'Additional disabled spouse relief RM6,000'),
    ('disabled_child', 800000::bigint, 'Additional disabled child relief RM8,000'),
    ('child_18_plus_education', 800000::bigint, 'Child 18+ in higher education relief RM8,000')
)
INSERT INTO public.pcb_reliefs (relief_type, amount, effective_year, description, rule_set_id)
SELECT nr.relief_type, nr.amount, es.effective_year, nr.description, es.rule_set_id
FROM existing_sets es
CROSS JOIN new_reliefs nr
ON CONFLICT (rule_set_id, effective_year, relief_type) DO NOTHING;
