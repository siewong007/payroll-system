-- December 2026 Production Launch & 2027 Statutory Transition Readiness:
--   1. Effective-dated LINDUNG 24 JAM (PERKESO SKBBK, effective 2026-06-01) table,
--      employee opt-out flag (prohibited for foreign workers), and finite-end guard
--      on verified statutory_rule_sets so 2026 rules never bleed into 2027.
--   2. Wage-period vs. pay-date / tax-year / statutory contribution-month columns and
--      external-verified provenance on payroll_runs; LINDUNG 24 JAM & CP38 columns on
--      payroll_items.
--   3. P0 Opening Balance & YTD Migration (payroll_opening_balance_batches with four-eyes
--      reconciliation, employee_opening_balances with immutable source JSON evidence),
--      employee TP1 claims (employee_tp1_claims), and CP38 directives (employee_cp38_directives).

-- ─── 1. Statutory rule sets: LINDUNG 24 JAM + finite effective_to gate ───

ALTER TABLE public.statutory_rule_sets
    DROP CONSTRAINT IF EXISTS statutory_rule_sets_code_check;
ALTER TABLE public.statutory_rule_sets
    ADD CONSTRAINT statutory_rule_sets_code_check
    CHECK (rule_code IN ('epf', 'socso', 'eis', 'pcb', 'lindung_24h'));

-- Backfill any pre-existing verified row that lacked an end date before adding
-- the finite-horizon constraint (prototype rows and existing 2024/2026 fixtures
-- already carry explicit end dates).
UPDATE public.statutory_rule_sets
SET effective_to = MAKE_DATE(EXTRACT(YEAR FROM effective_from)::int, 12, 31)
WHERE status = 'verified'
  AND effective_to IS NULL;

ALTER TABLE public.statutory_rule_sets
    DROP CONSTRAINT IF EXISTS statutory_rule_sets_verified_finite_end_check;
ALTER TABLE public.statutory_rule_sets
    ADD CONSTRAINT statutory_rule_sets_verified_finite_end_check
    CHECK (status <> 'verified' OR effective_to IS NOT NULL);

CREATE TABLE IF NOT EXISTS public.lindung_24h_rates (
    id uuid DEFAULT uuidv7() PRIMARY KEY,
    rule_set_id uuid NOT NULL REFERENCES public.statutory_rule_sets(id) ON DELETE RESTRICT,
    wage_from bigint NOT NULL,
    wage_to bigint NOT NULL,
    employee_contribution bigint NOT NULL,
    effective_from date NOT NULL,
    effective_to date,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT lindung_24h_rates_range_check
        CHECK (wage_from >= 0 AND wage_to >= wage_from AND employee_contribution >= 0),
    CONSTRAINT lindung_24h_rates_dates_check
        CHECK (effective_to IS NULL OR effective_to >= effective_from),
    CONSTRAINT lindung_24h_rates_no_overlapping_bands
        EXCLUDE USING gist (
            rule_set_id WITH =,
            int8range(wage_from, wage_to, '[]') WITH &&,
            daterange(effective_from, COALESCE(effective_to, 'infinity'::date), '[]') WITH &&
        )
);

CREATE INDEX IF NOT EXISTS idx_lindung_24h_rates_lookup
    ON public.lindung_24h_rates (rule_set_id, effective_from DESC, wage_from, wage_to);

ALTER TABLE public.employees
    ADD COLUMN IF NOT EXISTS lindung_24h_opted_out boolean NOT NULL DEFAULT false;

DO $employee_lindung_constraint$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'employees_lindung_24h_foreigner_check'
          AND conrelid = 'public.employees'::regclass
    ) THEN
        ALTER TABLE public.employees
            ADD CONSTRAINT employees_lindung_24h_foreigner_check
            CHECK (NOT (residency_status = 'foreigner'::public.residency_status AND lindung_24h_opted_out = TRUE));
    END IF;
END
$employee_lindung_constraint$;

-- ─── 2. Payroll runs & items: tax year, contribution month, LINDUNG 24h, CP38, external mode ───

ALTER TABLE public.payroll_runs
    ADD COLUMN IF NOT EXISTS tax_year integer,
    ADD COLUMN IF NOT EXISTS contribution_year integer,
    ADD COLUMN IF NOT EXISTS contribution_month integer,
    ADD COLUMN IF NOT EXISTS total_lindung_24h_employee bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS total_cp38 bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS calculation_mode text NOT NULL DEFAULT 'engine',
    ADD COLUMN IF NOT EXISTS external_source_system text,
    ADD COLUMN IF NOT EXISTS external_source_sha256 character varying(64),
    ADD COLUMN IF NOT EXISTS external_review_notes text;

UPDATE public.payroll_runs
SET tax_year = COALESCE(tax_year, period_year),
    contribution_year = COALESCE(contribution_year, period_year),
    contribution_month = COALESCE(contribution_month, period_month)
WHERE tax_year IS NULL OR contribution_year IS NULL OR contribution_month IS NULL;

ALTER TABLE public.payroll_runs
    ALTER COLUMN tax_year SET NOT NULL,
    ALTER COLUMN contribution_year SET NOT NULL,
    ALTER COLUMN contribution_month SET NOT NULL;

-- Ensure legacy INSERT callers (e.g. older backup archive restores) still populate
-- tax_year and statutory contribution month automatically before CHECK evaluation.
CREATE OR REPLACE FUNCTION public.payroll_runs_default_period_dimensions()
RETURNS trigger
LANGUAGE plpgsql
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

DROP TRIGGER IF EXISTS payroll_runs_default_period_dimensions_trigger ON public.payroll_runs;
CREATE TRIGGER payroll_runs_default_period_dimensions_trigger
    BEFORE INSERT ON public.payroll_runs
    FOR EACH ROW
    EXECUTE FUNCTION public.payroll_runs_default_period_dimensions();

DO $payroll_runs_launch_constraints$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'payroll_runs_tax_contribution_check'
          AND conrelid = 'public.payroll_runs'::regclass
    ) THEN
        ALTER TABLE public.payroll_runs
            ADD CONSTRAINT payroll_runs_tax_contribution_check
            CHECK (
                tax_year BETWEEN 2000 AND 2200
                AND contribution_year BETWEEN 2000 AND 2200
                AND contribution_month BETWEEN 1 AND 12
                AND total_lindung_24h_employee >= 0
                AND total_cp38 >= 0
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'payroll_runs_calculation_mode_check'
          AND conrelid = 'public.payroll_runs'::regclass
    ) THEN
        ALTER TABLE public.payroll_runs
            ADD CONSTRAINT payroll_runs_calculation_mode_check
            CHECK (calculation_mode IN ('engine', 'external_verified'));
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'payroll_runs_external_verified_metadata_check'
          AND conrelid = 'public.payroll_runs'::regclass
    ) THEN
        ALTER TABLE public.payroll_runs
            ADD CONSTRAINT payroll_runs_external_verified_metadata_check
            CHECK (
                calculation_mode <> 'external_verified'
                OR (
                    external_source_system IS NOT NULL
                    AND btrim(external_source_system) <> ''
                    AND external_source_sha256 ~ '^[0-9a-f]{64}$'
                )
            );
    END IF;
END
$payroll_runs_launch_constraints$;

CREATE INDEX IF NOT EXISTS idx_payroll_runs_company_tax_year
    ON public.payroll_runs (company_id, tax_year, period_year, period_month)
    WHERE status IN ('processed', 'pending_approval', 'approved', 'paid');

CREATE INDEX IF NOT EXISTS idx_payroll_runs_company_contribution
    ON public.payroll_runs (company_id, contribution_year, contribution_month)
    WHERE status IN ('approved', 'paid');

ALTER TABLE public.payroll_items
    ADD COLUMN IF NOT EXISTS lindung_24h_employee bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS ytd_lindung_24h_employee bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS cp38_amount bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS ytd_cp38 bigint NOT NULL DEFAULT 0;

DO $payroll_items_launch_constraints$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'payroll_items_lindung_cp38_non_negative_check'
          AND conrelid = 'public.payroll_items'::regclass
    ) THEN
        ALTER TABLE public.payroll_items
            ADD CONSTRAINT payroll_items_lindung_cp38_non_negative_check
            CHECK (
                lindung_24h_employee >= 0
                AND ytd_lindung_24h_employee >= 0
                AND cp38_amount >= 0
                AND ytd_cp38 >= 0
            );
    END IF;
END
$payroll_items_launch_constraints$;

-- ─── 3. P0 Opening Balances, TP1 Claims & CP38 Directives ───

CREATE TABLE IF NOT EXISTS public.payroll_opening_balance_batches (
    id uuid DEFAULT uuidv7() PRIMARY KEY,
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    tax_year integer NOT NULL CHECK (tax_year BETWEEN 2000 AND 2200),
    as_of_month integer NOT NULL CHECK (as_of_month BETWEEN 1 AND 11),
    source_system text NOT NULL CHECK (btrim(source_system) <> ''),
    source_filename text,
    source_sha256 character varying(64) NOT NULL CHECK (source_sha256 ~ '^[0-9a-f]{64}$'),
    status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'reconciled', 'superseded')),
    employee_count integer NOT NULL DEFAULT 0 CHECK (employee_count >= 0),
    control_total_gross bigint NOT NULL DEFAULT 0 CHECK (control_total_gross >= 0),
    control_total_taxable_gross bigint NOT NULL DEFAULT 0 CHECK (control_total_taxable_gross >= 0),
    control_total_pcb bigint NOT NULL DEFAULT 0 CHECK (control_total_pcb >= 0),
    control_total_epf_employee bigint NOT NULL DEFAULT 0 CHECK (control_total_epf_employee >= 0),
    control_total_epf_employer bigint NOT NULL DEFAULT 0 CHECK (control_total_epf_employer >= 0),
    control_total_socso_employee bigint NOT NULL DEFAULT 0 CHECK (control_total_socso_employee >= 0),
    control_total_socso_employer bigint NOT NULL DEFAULT 0 CHECK (control_total_socso_employer >= 0),
    control_total_eis_employee bigint NOT NULL DEFAULT 0 CHECK (control_total_eis_employee >= 0),
    control_total_eis_employer bigint NOT NULL DEFAULT 0 CHECK (control_total_eis_employer >= 0),
    control_total_lindung_24h_employee bigint NOT NULL DEFAULT 0 CHECK (control_total_lindung_24h_employee >= 0),
    control_total_cp38 bigint NOT NULL DEFAULT 0 CHECK (control_total_cp38 >= 0),
    control_total_zakat bigint NOT NULL DEFAULT 0 CHECK (control_total_zakat >= 0),
    notes text,
    imported_by uuid NOT NULL REFERENCES public.users(id) ON DELETE RESTRICT,
    imported_at timestamp with time zone DEFAULT now() NOT NULL,
    reconciled_by uuid REFERENCES public.users(id) ON DELETE RESTRICT,
    reconciled_at timestamp with time zone,
    reconciliation_notes text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT payroll_opening_balance_batches_id_company_key UNIQUE (id, company_id),
    CONSTRAINT payroll_opening_balance_batches_four_eyes_check
        CHECK (
            status <> 'reconciled'
            OR (
                reconciled_by IS NOT NULL
                AND reconciled_at IS NOT NULL
                AND reconciled_by <> imported_by
            )
        )
);

CREATE UNIQUE INDEX IF NOT EXISTS payroll_opening_balance_batches_one_reconciled
    ON public.payroll_opening_balance_batches (company_id, tax_year)
    WHERE status = 'reconciled';

CREATE INDEX IF NOT EXISTS idx_opening_balance_batches_company_year
    ON public.payroll_opening_balance_batches (company_id, tax_year DESC, imported_at DESC);

DROP TRIGGER IF EXISTS payroll_opening_balance_batches_company_immutable_trigger
    ON public.payroll_opening_balance_batches;
CREATE TRIGGER payroll_opening_balance_batches_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.payroll_opening_balance_batches
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TABLE IF NOT EXISTS public.employee_opening_balances (
    id uuid DEFAULT uuidv7() PRIMARY KEY,
    batch_id uuid NOT NULL,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL CHECK (tax_year BETWEEN 2000 AND 2200),
    as_of_month integer NOT NULL CHECK (as_of_month BETWEEN 1 AND 11),
    months_worked integer NOT NULL DEFAULT 0 CHECK (months_worked BETWEEN 0 AND 11),
    basic_ytd bigint NOT NULL DEFAULT 0 CHECK (basic_ytd >= 0),
    allowances_ytd bigint NOT NULL DEFAULT 0 CHECK (allowances_ytd >= 0),
    bonus_ytd bigint NOT NULL DEFAULT 0 CHECK (bonus_ytd >= 0),
    commission_ytd bigint NOT NULL DEFAULT 0 CHECK (commission_ytd >= 0),
    overtime_ytd bigint NOT NULL DEFAULT 0 CHECK (overtime_ytd >= 0),
    unpaid_leave_ytd bigint NOT NULL DEFAULT 0 CHECK (unpaid_leave_ytd >= 0),
    non_taxable_ytd bigint NOT NULL DEFAULT 0 CHECK (non_taxable_ytd >= 0),
    gross_ytd bigint NOT NULL DEFAULT 0 CHECK (gross_ytd >= 0),
    taxable_gross_ytd bigint NOT NULL DEFAULT 0 CHECK (taxable_gross_ytd >= 0),
    epf_employee_ytd bigint NOT NULL DEFAULT 0 CHECK (epf_employee_ytd >= 0),
    epf_employer_ytd bigint NOT NULL DEFAULT 0 CHECK (epf_employer_ytd >= 0),
    socso_employee_ytd bigint NOT NULL DEFAULT 0 CHECK (socso_employee_ytd >= 0),
    socso_employer_ytd bigint NOT NULL DEFAULT 0 CHECK (socso_employer_ytd >= 0),
    eis_employee_ytd bigint NOT NULL DEFAULT 0 CHECK (eis_employee_ytd >= 0),
    eis_employer_ytd bigint NOT NULL DEFAULT 0 CHECK (eis_employer_ytd >= 0),
    lindung_24h_employee_ytd bigint NOT NULL DEFAULT 0 CHECK (lindung_24h_employee_ytd >= 0),
    pcb_ytd bigint NOT NULL DEFAULT 0 CHECK (pcb_ytd >= 0),
    cp38_ytd bigint NOT NULL DEFAULT 0 CHECK (cp38_ytd >= 0),
    zakat_ytd bigint NOT NULL DEFAULT 0 CHECK (zakat_ytd >= 0),
    net_ytd bigint NOT NULL DEFAULT 0 CHECK (net_ytd >= 0),
    tp1_relief_ytd bigint NOT NULL DEFAULT 0 CHECK (tp1_relief_ytd >= 0),
    source_reference text,
    raw_source_json jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT employee_opening_balances_batch_tenant_fkey
        FOREIGN KEY (batch_id, company_id)
        REFERENCES public.payroll_opening_balance_batches(id, company_id)
        ON DELETE CASCADE,
    CONSTRAINT employee_opening_balances_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id)
        REFERENCES public.employees(id, company_id)
        ON DELETE RESTRICT,
    CONSTRAINT employee_opening_balances_batch_emp_key
        UNIQUE (batch_id, employee_id)
);

CREATE INDEX IF NOT EXISTS idx_employee_opening_balances_lookup
    ON public.employee_opening_balances (company_id, tax_year, employee_id);

DROP TRIGGER IF EXISTS employee_opening_balances_company_immutable_trigger
    ON public.employee_opening_balances;
CREATE TRIGGER employee_opening_balances_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_opening_balances
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TABLE IF NOT EXISTS public.employee_tp1_claims (
    id uuid DEFAULT uuidv7() PRIMARY KEY,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL CHECK (tax_year BETWEEN 2000 AND 2200),
    claim_month integer NOT NULL CHECK (claim_month BETWEEN 1 AND 12),
    relief_code character varying(64) NOT NULL CHECK (btrim(relief_code) <> ''),
    amount_sen bigint NOT NULL CHECK (amount_sen >= 0),
    description text,
    source_reference text,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT employee_tp1_claims_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id)
        REFERENCES public.employees(id, company_id)
        ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_employee_tp1_claims_lookup
    ON public.employee_tp1_claims (company_id, tax_year, employee_id);

DROP TRIGGER IF EXISTS employee_tp1_claims_company_immutable_trigger
    ON public.employee_tp1_claims;
CREATE TRIGGER employee_tp1_claims_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_tp1_claims
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE TABLE IF NOT EXISTS public.employee_cp38_directives (
    id uuid DEFAULT uuidv7() PRIMARY KEY,
    company_id uuid NOT NULL,
    employee_id uuid NOT NULL,
    tax_year integer NOT NULL CHECK (tax_year BETWEEN 2000 AND 2200),
    directive_reference text NOT NULL CHECK (btrim(directive_reference) <> ''),
    monthly_amount bigint NOT NULL CHECK (monthly_amount > 0),
    start_month integer NOT NULL CHECK (start_month BETWEEN 1 AND 12),
    end_month integer NOT NULL CHECK (end_month BETWEEN 1 AND 12 AND end_month >= start_month),
    is_active boolean NOT NULL DEFAULT true,
    notes text,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT employee_cp38_directives_employee_tenant_fkey
        FOREIGN KEY (employee_id, company_id)
        REFERENCES public.employees(id, company_id)
        ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_employee_cp38_directives_lookup
    ON public.employee_cp38_directives (company_id, tax_year, employee_id)
    WHERE is_active = TRUE;

DROP TRIGGER IF EXISTS employee_cp38_directives_company_immutable_trigger
    ON public.employee_cp38_directives;
CREATE TRIGGER employee_cp38_directives_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.employee_cp38_directives
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();
