-- Merit and demerit scoring for one company.
--
-- Version 1043 sits above the retired production history (versions 3, 4, and
-- 1000–1042). A file named 0003_* would reuse version 3. On those databases
-- the baseline adoption step would stamp it applied and never create these
-- tables. Fresh databases apply 0001, 0002, then this file.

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
    CONSTRAINT merit_items_pkey PRIMARY KEY (id),
    CONSTRAINT merit_items_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT merit_items_polarity_check CHECK (polarity IN ('merit', 'demerit')),
    CONSTRAINT merit_items_score_mode_check CHECK (score_mode IN ('fixed', 'per_minute')),
    CONSTRAINT merit_items_points_check CHECK (
        (polarity = 'merit' AND score_mode = 'fixed' AND points BETWEEN 1 AND 50)
        OR (polarity = 'demerit' AND score_mode = 'fixed' AND points BETWEEN -50 AND -1)
        OR (polarity = 'demerit' AND score_mode = 'per_minute' AND points BETWEEN -60 AND -1)
    )
);

CREATE UNIQUE INDEX merit_items_company_template_key
    ON public.merit_items (company_id, template_key)
    WHERE template_key IS NOT NULL;

CREATE INDEX merit_items_company_department_idx
    ON public.merit_items (company_id, department, sort_order);

CREATE TRIGGER merit_items_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.merit_items
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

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
    CONSTRAINT merit_entries_pkey PRIMARY KEY (id),
    CONSTRAINT merit_entries_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT merit_entries_employee_id_fkey FOREIGN KEY (employee_id) REFERENCES public.employees(id) ON DELETE CASCADE,
    CONSTRAINT merit_entries_item_id_fkey FOREIGN KEY (item_id) REFERENCES public.merit_items(id) ON DELETE RESTRICT,
    CONSTRAINT merit_entries_recorded_by_fkey FOREIGN KEY (recorded_by) REFERENCES public.users(id) ON DELETE SET NULL,
    CONSTRAINT merit_entries_quantity_check CHECK (quantity BETWEEN 1 AND 1440),
    CONSTRAINT merit_entries_points_applied_check CHECK (points_applied <> 0)
);

CREATE INDEX merit_entries_company_employee_date_idx
    ON public.merit_entries (company_id, employee_id, occurred_on);

CREATE INDEX merit_entries_company_date_idx
    ON public.merit_entries (company_id, occurred_on);

CREATE TRIGGER merit_entries_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.merit_entries
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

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

CREATE TRIGGER merit_entries_same_company_trigger
    BEFORE INSERT ON public.merit_entries
    FOR EACH ROW EXECUTE FUNCTION public.enforce_merit_entry_same_company();
