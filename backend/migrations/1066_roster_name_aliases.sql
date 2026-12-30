-- Roster nicknames that an admin matched to an employee during a Duty Roster
-- import. The next import of the same nickname matches automatically.

CREATE TABLE public.roster_name_aliases (
    company_id uuid NOT NULL REFERENCES public.companies(id) ON DELETE CASCADE,
    alias text NOT NULL,
    employee_id uuid NOT NULL,
    created_by uuid REFERENCES public.users(id) ON DELETE SET NULL,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    CONSTRAINT roster_name_aliases_pkey PRIMARY KEY (company_id, alias),
    CONSTRAINT roster_name_aliases_alias_check CHECK (char_length(alias) BETWEEN 1 AND 100),
    CONSTRAINT roster_name_aliases_employee_company_fkey
        FOREIGN KEY (employee_id, company_id) REFERENCES public.employees(id, company_id) ON DELETE CASCADE
);

CREATE INDEX idx_roster_name_aliases_employee
    ON public.roster_name_aliases USING btree (employee_id);
